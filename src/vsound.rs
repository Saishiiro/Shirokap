//! Le son d'une vidéo exportée quand on l'a réglé (« Son » dans l'éditeur) : chaque piste du résultat est
//! recopiée telle quelle si rien ne la change, silencieuse si elle est coupée, sinon refaite : ses pistes
//! d'origine décodées, chacune à son volume, additionnées (`mixdown.rs`) et réencodées en AAC. À part de
//! la vidéo, en même temps qu'elle ; un fichier par piste, ajouté ensuite (`mp4join.rs`).
use crate::common::log;
use crate::mixdown::{Limiter, Mixer};
use crate::montage::TrackOut;
use crate::vexport::{aac_bytes, aac_type, fade, hr, pcm_type, pick_packets, write_pcm, writer, Plan, CANCELLED};
use std::path::Path;
use windows::{core::HSTRING, Win32::Media::MediaFoundation::*};

/// Écrit la piste `out` du résultat dans `path`. `sources` : les pistes de la source, si elles peuvent être
/// recopiées sans les décoder. `stop` : arrêter là.
pub(crate) fn write(p: &Plan, k: usize, out: &TrackOut, sources: Option<&[crate::mp4audio::Track]>, path: &Path, stop: &dyn Fn() -> bool) -> Result<(), String> {
    let len = p.pieces.iter().map(|&(a, b)| (b - a) as f64).sum::<f64>() / 1000.0;
    let speed = p.speed as f64;
    let parts = match (out, sources) {
        (TrackOut::Same(i), Some(t)) if p.copy_audio => {
            let t = t.get(*i).ok_or("audio copy: no such track")?;
            let kept = pick_packets(&t.packets, p.t0, &p.pieces);
            crate::mp4audio::write(&p.src, t, &kept, path).map_err(|e| format!("audio copy: {e}"))?;
            log(&format!("video export: audio track {k}: track {i} of the original, {} packets copied as is", kept.len()));
            return Ok(());
        }
        (TrackOut::Mix(m), Some(t)) if m.is_empty() => {
            // coupée : du silence, sans rien encoder (si on connaît celui de ce format)
            match t.first().map(|t| crate::mp4audio::silence(t, len / speed, path)) {
                Some(Ok(())) => {
                    log(&format!("video export: audio track {k}: silent"));
                    return Ok(());
                }
                e => log(&format!("video export: audio track {k}: silence encoded ({e:?})")),
            }
            Vec::new()
        }
        (TrackOut::Same(i), _) => vec![(*i, 1.0)],
        (TrackOut::Mix(m), _) => m.clone(),
    };
    let what: Vec<String> = parts.iter().map(|(i, g)| format!("track {i} at {:.0} %", g * 100.0)).collect();
    log(&format!("video export: audio track {k}: made from {}", if what.is_empty() { "silence".into() } else { what.join(" + ") }));
    unsafe { mix(p, k, &parts, len, path, stop) }
}

/// Une piste lue : son flux, son rang dans le mélange, son volume, finie.
struct Part {
    stream: u32,
    gain: f32,
    done: bool,
}

unsafe fn mix(p: &Plan, k: usize, parts: &[(usize, f32)], len: f64, path: &Path, stop: &dyn Fn() -> bool) -> Result<(), String> {
    crate::vdec::init();
    let order = crate::vdec::audio_order(&p.src);
    let r = MFCreateSourceReaderFromURL(&HSTRING::from(p.src.as_os_str()), None).map_err(hr("open sound"))?;
    let _ = r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false);
    let mut list: Vec<Part> = Vec::new();
    // le format de la première piste vaut pour toutes (une piste coupée : celui de la première du fichier)
    let mut pcm = None;
    let wanted: Vec<(usize, f32)> = if parts.is_empty() { vec![(0, 0.0)] } else { parts.to_vec() };
    let same = |a: &IMFMediaType, b: &IMFMediaType| [&MF_MT_AUDIO_SAMPLES_PER_SECOND, &MF_MT_AUDIO_NUM_CHANNELS].iter().all(|key| a.GetUINT32(*key).ok() == b.GetUINT32(*key).ok());
    for &(i, gain) in &wanted {
        let s = *order.get(i).ok_or("sound: no such track")?;
        r.SetStreamSelection(s, true).map_err(hr("sound stream"))?;
        let t = pcm_type(&r, s).ok_or("sound: not decodable")?;
        match &pcm {
            None => pcm = Some(t),
            Some(first) if same(first, &t) => {}
            Some(_) => return Err("sound: tracks of different formats".into()),
        }
        list.push(Part { stream: s, gain, done: parts.is_empty() });
    }
    let pcm = pcm.ok_or("sound: no track")?;
    let rate = pcm.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND).map_err(hr("audio type"))? as f64;
    let ch = pcm.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).map_err(hr("audio type"))?.max(1) as usize;
    // le débit : celui de la piste d'origine la plus lourde de celles qu'on mélange
    let bps = crate::mp4tracks::audio_tracks(&p.src, 3000).and_then(|f| {
        let of = |i: usize| f.get(i).filter(|t| !t.1.is_empty()).map(|t| t.1.iter().map(|&x| x as f64).sum::<f64>() / t.1.len() as f64 * 8.0 * rate / 1024.0);
        wanted.iter().filter_map(|&(i, _)| of(i)).chain(of(k)).reduce(f64::max)
    });
    let w = writer(path, false).map_err(hr("audio writer"))?;
    let out = w.AddStream(&aac_type(&pcm, aac_bytes(bps)).map_err(hr("audio out"))?).map_err(hr("audio encoder"))?;
    w.SetInputMediaType(out, &pcm, None).map_err(hr("audio encoder input"))?;
    w.BeginWriting().map_err(hr("begin audio"))?;

    let speed = p.speed as f64;
    let mut mixer = Mixer::new(ch, rate, list.len());
    let mut limiter = Limiter::new(ch, rate);
    let mut stretch = (speed != 1.0).then(|| crate::stretch::Stretch::new(ch, rate as u32, speed));
    // la longueur du résultat ; le son s'arrête avec l'image
    let cap = (len / speed * rate).round() as u64;
    let mut written = 0u64;
    let mut put = |x: &[f32]| -> Result<bool, String> {
        for x in x.chunks(ch * 8192) {
            let n = ((x.len() / ch) as u64).min(cap.saturating_sub(written));
            if n == 0 {
                return Ok(false);
            }
            let bytes: Vec<u8> = x[..n as usize * ch].iter().flat_map(|&v| ((v * 32767.0).round().clamp(-32768.0, 32767.0) as i16).to_le_bytes()).collect();
            let at = |f: u64| (f as f64 / rate * 1e7).round() as i64;
            write_pcm(&w, out, &bytes, at(written), at(written + n) - at(written)).map_err(hr("encode audio"))?;
            written += n;
        }
        Ok(true)
    };
    // du mélange au fichier : protection contre la saturation, vitesse. Faux : le résultat est complet.
    let mut pass = |x: Vec<f32>, end: bool| -> Result<bool, String> {
        let mut y = Vec::new();
        limiter.push(&x, &mut y);
        if end {
            limiter.finish(&mut y);
            // (ce que l'étirement retient encore : poussé dehors par un peu de silence)
            y.resize(y.len() + (rate * 0.1) as usize * ch, 0.0);
        }
        match &mut stretch {
            Some(s) => {
                s.push(&y);
                let mut z = Vec::new();
                s.pull(&mut z);
                put(&z)
            }
            None => put(&y),
        }
    };

    let mut out_at = Vec::with_capacity(p.pieces.len());
    let mut acc = 0.0f64;
    for &(a, b) in &p.pieces {
        out_at.push(acc);
        acc += (b - a) as f64 / 1000.0;
    }
    let secs = |ms: u32| p.t0 + ms as f64 / 1000.0;
    let end = secs(p.pieces.last().map_or(0, |x| x.1));
    while list.iter().any(|t| !t.done) {
        if stop() {
            return Err(CANCELLED.into());
        }
        let (mut idx, mut flags, mut ts, mut sample) = (0u32, 0u32, 0i64, None);
        if let Err(e) = r.ReadSample(MF_SOURCE_READER_ANY_STREAM.0 as u32, 0, Some(&mut idx), Some(&mut flags), Some(&mut ts), Some(&mut sample)) {
            log(&format!("video export: sound not read further ({e})"));
            break; // le reste est silencieux (comme la vidéo, qui s'arrête là)
        }
        let Some(j) = list.iter().position(|t| t.stream == idx) else { continue };
        if list[j].done {
            continue;
        }
        if let Some(s) = sample {
            let buf = s.ConvertToContiguousBuffer().map_err(hr("audio buffer"))?;
            let (mut ptr, mut n) = (std::ptr::null_mut(), 0u32);
            buf.Lock(&mut ptr, None, Some(&mut n)).map_err(hr("audio buffer"))?;
            let data = std::slice::from_raw_parts(ptr, n as usize).to_vec();
            let _ = buf.Unlock();
            let ba = 2 * ch;
            let frames = data.len() / ba;
            let t0 = ts as f64 / 1e7;
            let t1 = t0 + frames as f64 / rate;
            for (i, &(a, b)) in p.pieces.iter().enumerate() {
                let (pa, pb) = (secs(a), secs(b));
                if t1 <= pa || t0 >= pb {
                    continue;
                }
                let f0 = (((pa - t0) * rate).round().max(0.0) as usize).min(frames);
                let f1 = (((pb - t0) * rate).round().max(0.0) as usize).min(frames);
                if f1 <= f0 {
                    continue;
                }
                let mut seg = data[f0 * ba..f1 * ba].to_vec();
                let first = t0 + f0 as f64 / rate;
                // fondu aux coupes, pas au tout début ni à la toute fin de la vidéo
                fade(&mut seg, ch, rate, first, (pa, pb), a > 0, b < p.total);
                let x: Vec<f32> = seg.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
                mixer.add(j, out_at[i] + (first - pa), &x, list[j].gain);
            }
            list[j].done |= t1 >= end;
        }
        list[j].done |= flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0;
        if list[j].done {
            mixer.done(j);
            let _ = r.SetStreamSelection(idx, false);
        }
        let x = mixer.take();
        if !x.is_empty() {
            pass(x, false)?;
        }
    }
    (0..list.len()).for_each(|j| mixer.done(j));
    let rest = mixer.take();
    let mut more = pass(rest, true)?;
    // la fin, silencieuse si le son s'arrête avant l'image
    for _ in 0..(len * rate / 4096.0) as usize + 2 {
        if stop() {
            return Err(CANCELLED.into());
        }
        if !more {
            break;
        }
        more = pass(vec![0.0f32; ch * 4096], false)?;
    }
    w.Finalize().map_err(hr("finalize audio"))
}

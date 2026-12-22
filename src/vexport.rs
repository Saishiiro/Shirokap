//! Export d'une vidéo modifiée dans l'éditeur. Seules les images des morceaux gardés sont écrites, à
//! l'image près : la vidéo est décodée puis réencodée par Media Foundation, avec l'encodeur de la carte
//! graphique s'il y en a un (sinon celui de Windows), au même débit que l'original (même qualité).
//!
//! Le son, s'il n'est pas modifié (vitesse normale), est recopié tel quel, comme le fait FFmpeg (« copie
//! de flux ») : ses paquets AAC (21 à 23 ms chacun) sont gardés ou enlevés, sans être décodés, donc sans
//! aucune perte et au même poids que l'original (`mp4audio.rs`, sans passer par l'écriture MP4 de
//! Windows). Sinon (ou si le résultat ne se relit pas), il est décodé puis réencodé, coupé à
//! l'échantillon près avec un fondu de 5 ms à chaque coupe (pas de « clic »).
//!
//! Toutes les pistes audio sont gardées, dans l'ordre du fichier (le mélange d'abord) : le MP4 de
//! Windows n'en accepte qu'une, les autres sont écrites chacune dans un fichier à part puis ajoutées
//! (`mp4join.rs`). Tout s'écrit dans un fichier caché à côté de la destination, renommé à la fin :
//! l'original reste intact si l'export échoue ou est annulé.

use crate::common::{log, mark_clip, thread_role};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};
use windows::{
    core::{GUID, HSTRING},
    Win32::{Media::MediaFoundation::*, System::Com::CoTaskMemFree, System::Variant::VARIANT},
};

/// Le format de la vidéo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Codec {
    H264,
    Hevc,
    Av1,
}

impl Codec {
    fn guid(self) -> GUID {
        match self {
            Codec::H264 => MFVideoFormat_H264,
            Codec::Hevc => MFVideoFormat_HEVC,
            Codec::Av1 => MFVideoFormat_AV1,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Codec::H264 => "H.264",
            Codec::Hevc => "HEVC",
            Codec::Av1 => "AV1",
        }
    }
}

/// Le format de la vidéo dans le fichier (None : un autre, ou illisible).
pub fn source_codec(path: &Path) -> Option<Codec> {
    crate::vdec::init();
    unsafe {
        let r = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), None).ok()?;
        let mt = r.GetNativeMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, 0).ok()?;
        let sub = mt.GetGUID(&MF_MT_SUBTYPE).ok()?;
        [Codec::H264, Codec::Hevc, Codec::Av1].into_iter().find(|c| c.guid() == sub)
    }
}

/// Ce PC sait-il encoder dans ce format (carte graphique, ou Windows) ? H.264 : toujours.
pub fn can_encode(c: Codec) -> bool {
    if c == Codec::H264 {
        return true;
    }
    crate::vdec::init();
    unsafe {
        let out = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: c.guid() };
        let (mut list, mut n) = (std::ptr::null_mut::<Option<IMFActivate>>(), 0u32);
        let flags = MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SYNCMFT | MFT_ENUM_FLAG_ASYNCMFT | MFT_ENUM_FLAG_LOCALMFT | MFT_ENUM_FLAG_SORTANDFILTER;
        if MFTEnumEx(MFT_CATEGORY_VIDEO_ENCODER, flags, None, Some(&out), &mut list, &mut n).is_err() {
            return false;
        }
        if !list.is_null() {
            for i in 0..n as usize {
                drop(std::ptr::read(list.add(i)));
            }
            CoTaskMemFree(Some(list as *const _));
        }
        n > 0
    }
}

/// Débit de la vidéo exportée (bits par seconde) : celui de l'original (même qualité). Passer de HEVC
/// ou AV1 à H.264 en demande plus pour la même qualité.
pub fn bitrate(src: &Path, from: Option<Codec>, to: Codec) -> u32 {
    let base = crate::mp4tracks::video_bitrate(src).unwrap_or(12_000_000) as f64;
    let k = match (from, to) {
        (Some(Codec::Hevc), Codec::H264) => 1.5,
        (Some(Codec::Av1), Codec::H264) => 1.7,
        _ => 1.0,
    };
    (base * k).clamp(250_000.0, 150_000_000.0) as u32
}

/// Ce qu'il faut exporter : la source, la destination (une copie, ou l'original à remplacer), les
/// morceaux gardés (ms depuis la première image) et le début de chaque image (ms), l'instant de la
/// première image chez Media Foundation, le format, et si le résultat est un clip.
pub struct Plan {
    pub src: PathBuf,
    pub dst: PathBuf,
    pub pieces: Vec<(u32, u32)>,
    pub start: Arc<Vec<u32>>,
    pub total: u32,
    pub t0: f64,
    pub codec: Codec,
    pub bitrate: u32,
    /// débit en H.264, si son format ne peut pas être encodé ici finalement
    pub h264_bitrate: u32,
    pub clip: bool,
    /// le son n'est pas modifié (vitesse normale) : il est recopié tel quel
    pub copy_audio: bool,
    /// la taille des images dans l'éditeur, la zone gardée (dans ces pixels), la taille de sortie par
    /// rapport à elle, la vitesse (×0,25 à ×4)
    pub frame: (u32, u32),
    pub crop: Option<[u32; 4]>,
    pub scale: f32,
    pub speed: f32,
    /// les annotations (en pixels de l'éditeur, avant le recadrage)
    pub notes: Vec<crate::montage::Note>,
    /// le son réglé dans l'éditeur : les pistes du résultat (None : celles de l'original, inchangées)
    pub sound: Option<Vec<crate::montage::TrackOut>>,
    /// l'original remplacé est d'abord mis là (caché) au lieu d'être écrasé : l'éditeur, qui reste
    /// ouvert, continue de le lire
    pub keep: Option<PathBuf>,
}

/// Un export en cours : sa progression (pour mille), son résultat (le fichier écrit), et de quoi l'arrêter.
pub struct Job {
    pub progress: Arc<AtomicU32>,
    cancel: Arc<AtomicBool>,
    pub rx: mpsc::Receiver<Result<PathBuf, String>>,
    pub started: Instant,
}

/// Le résultat d'un export arrêté par « Annuler ».
pub const CANCELLED: &str = "cancelled";

impl Job {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }

    /// La galerie se ferme : arrête l'export et attend (un peu) qu'il ait effacé ses fichiers de travail.
    pub fn stop(&self) {
        self.cancel();
        let _ = self.rx.recv_timeout(Duration::from_secs(4));
    }
}

pub fn start(plan: Plan) -> Job {
    job("video export", move |p, c| run(&plan, p, c))
}

/// Un travail long de l'éditeur dans un fil à part, `what` dans le journal : la progression (pour mille)
/// et l'annulation passent par `Job`.
pub fn job(what: &'static str, work: impl FnOnce(&AtomicU32, &AtomicBool) -> Result<PathBuf, String> + Send + 'static) -> Job {
    let progress = Arc::new(AtomicU32::new(0));
    let cancel = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let (p, c) = (progress.clone(), cancel.clone());
    std::thread::spawn(move || {
        thread_role(what);
        let t = Instant::now();
        let r = work(&p, &c);
        match &r {
            Ok(_) => log(&format!("{what}: done in {:.1} s", t.elapsed().as_secs_f32())),
            Err(e) if e == CANCELLED => log(&format!("{what}: cancelled")),
            Err(e) => log(&format!("{what}: failed: {e}")),
        }
        let _ = tx.send(r);
    });
    Job { progress, cancel, rx, started: Instant::now() }
}

fn run(p: &Plan, progress: &AtomicU32, cancel: &AtomicBool) -> Result<PathBuf, String> {
    let dir = p.dst.parent().ok_or("no folder")?.to_path_buf();
    // caché (le point) et sans « .mp4 » : ni la galerie ni la reprise des enregistrements ne le prennent
    let tmp = |k: usize| dir.join(format!(".shirokap-export-{}-{k}.part", std::process::id()));
    let mut temps = Vec::new();
    let r = (|| -> Result<PathBuf, String> {
        // l'encodeur peut refuser de démarrer (format ou taille qu'il ne prend pas) : H.264, puis
        // l'encodeur de Windows plutôt que celui de la carte graphique
        let mut tries = vec![(p.codec, p.bitrate, true)];
        if p.codec != Codec::H264 {
            tries.push((Codec::H264, p.h264_bitrate, true));
        }
        tries.push((Codec::H264, p.h264_bitrate, false));
        let main = tmp(0);
        // (le son réglé : ses pistes inchangées et le silence peuvent être recopiés, même à une autre vitesse
        // pour le silence)
        let (mut i, mut copy, mut boost) = (0, p.copy_audio || p.sound.is_some(), true);
        // le son recopié : les pistes de la source (sinon : décodé et réencodé)
        let mut sources = None;
        if copy {
            match crate::mp4audio::tracks(&p.src) {
                Ok(t) => sources = Some(t),
                Err(e) => {
                    log(&format!("video export: sound not copied as is ({e}), re-encoded"));
                    copy = false;
                }
            }
        }
        loop {
            let (codec, bitrate, hw) = tries[i];
            // (dans le journal, pour comprendre un résultat inattendu)
            log(&format!(
                "video export: {} {} at {} kb/s (source {} kb/s), {} piece(s), first frame at {:.3} s, sound {}{}",
                codec.name(),
                if hw { "(graphics card allowed)" } else { "(Windows encoder)" },
                bitrate / 1000,
                crate::mp4tracks::video_bitrate(&p.src).unwrap_or(0) / 1000,
                p.pieces.len(),
                p.t0,
                if p.sound.is_some() { "set in the editor" } else if copy { "copied as is" } else { "re-encoded" },
                if p.clip { ", clip" } else { "" }
            ));
            let mut started = false;
            // le son réglé dans l'éditeur : fait à part, en même temps que la vidéo
            let failed = AtomicBool::new(false);
            let (r, made) = std::thread::scope(|s| {
                let made = p.sound.as_ref().map(|outs| {
                    let from = sources.as_deref().filter(|_| copy);
                    let (tmp, failed) = (&tmp, &failed);
                    s.spawn(move || -> Result<usize, String> {
                        let stop = || cancel.load(Ordering::Acquire) || failed.load(Ordering::Acquire);
                        for (k, out) in outs.iter().enumerate() {
                            crate::vsound::write(p, k, out, from, &tmp(1 + k), &stop)?;
                        }
                        Ok(outs.len())
                    })
                });
                let r = unsafe { encode(p, codec, bitrate, hw, !copy && p.sound.is_none(), boost, &tmp, &mut temps, &mut started, progress, cancel) };
                failed.store(r.is_err(), Ordering::Release);
                (r, made.map(|h| h.join().unwrap_or_else(|_| Err("sound: stopped".into()))))
            });
            if let Some(outs) = &p.sound {
                temps.extend((0..outs.len()).map(|k| tmp(1 + k)));
            }
            let r = r.and_then(|(n, (fw, fh))| {
                // le son recopié : un fichier par piste, ajoutés à la vidéo
                let n = match sources.as_ref().filter(|_| copy) {
                    _ if made.is_some() => made.transpose()?.unwrap_or(0),
                    Some(tracks) => {
                        for (k, t) in tracks.iter().enumerate() {
                            let kept = pick_packets(&t.packets, p.t0, &p.pieces);
                            let path = tmp(1 + k);
                            temps.push(path.clone());
                            crate::mp4audio::write(&p.src, t, &kept, &path).map_err(|e| format!("audio copy: {e}"))?;
                            let kb = |b: f64| b * 8.0 / 1000.0;
                            let bytes = |it: &mut dyn Iterator<Item = u32>| it.map(f64::from).sum::<f64>();
                            let secs: f64 = t.packets.iter().map(|x| x.dur).sum();
                            log(&format!(
                                "video export: audio track {k}: {} of {} packets copied as is ({:.0} kb/s)",
                                kept.len(),
                                t.packets.len(),
                                if secs > 0.0 { kb(bytes(&mut t.packets.iter().map(|x| x.size))) / secs } else { 0.0 }
                            ));
                        }
                        tracks.len()
                    }
                    None => n,
                };
                // les pistes séparées (son du PC, micro) : ajoutées après le mélange
                let extras: Vec<&Path> = temps.iter().skip(1).map(PathBuf::as_path).collect();
                crate::mp4join::add_tracks(&main, &extras).map_err(|e| format!("tracks: {e}"))?;
                // une seule piste jouée par défaut, le mélange (les autres : au choix dans un lecteur) ;
                // avant la vérification du son : plusieurs pistes actives d'un même groupe, c'est un
                // fichier que des lecteurs refusent
                if n > 1 {
                    crate::mp4tracks::first_audio_only(&main).map_err(|e| format!("tracks: {e}"))?;
                }
                // le débit de la première image ramené ensuite : vérifié (un encodeur qui l'aurait gardé
                // donnerait un fichier bien plus lourd ; alors de nouveau, sans)
                let secs = p.pieces.iter().map(|&(a, b)| (b - a) as f64).sum::<f64>() / 1000.0;
                if let Some(avg) = crate::mp4tracks::video_bitrate(&main) {
                    log(&format!("video export: result's video {} kb/s for {} kb/s aimed", avg / 1000, bitrate / 1000));
                    if boost && secs >= 5.0 && avg as f64 > bitrate as f64 * 2.5 {
                        return Err(format!("boost: result at {} kb/s for {} kb/s", avg / 1000, bitrate / 1000));
                    }
                }
                // la taille des images dans l'index (l'écriture de Windows y met parfois celle, arrondie,
                // de l'encodeur)
                match crate::mp4tracks::fix_video_size(&main, fw, fh) {
                    Ok(Some((w0, h0))) => log(&format!("video export: size in the file corrected from {w0} x {h0} to {fw} x {fh}")),
                    Ok(None) => {}
                    Err(e) => log(&format!("video export: size in the file not checked ({e})")),
                }
                // AV1 : la taille maximale annoncée par l'encodeur (dans l'index et dans le flux)
                match crate::mp4tracks::fix_av1_size(&main, fw, fh) {
                    Ok(Some((w0, h0))) => log(&format!("video export: AV1 max size corrected from {w0} x {h0} to {fw} x {fh}")),
                    Ok(None) => {}
                    Err(e) => log(&format!("video export: AV1 max size left as is ({e})")),
                }
                // (dans le journal : la première image du résultat, une image clé, comparée à celles de
                // l'original)
                if let (Some(out), Some(src)) = (crate::mp4tracks::video_frame_sizes(&main), crate::mp4tracks::video_frame_sizes(&p.src)) {
                    let first: Vec<String> = out.iter().take(3).map(|b| format!("{:.1}", *b as f64 / 1000.0)).collect();
                    log(&format!("video export: result's first frames {} KB; the original's biggest frame {:.1} KB", first.join(", "), src.iter().max().copied().unwrap_or(0) as f64 / 1000.0));
                }
                // le son recopié se lit bien avec Windows (sinon : réencodé, plus bas). Le même test sur
                // l'original, s'il échoue : un test qui échoue aussi sur l'original ne dit rien du son
                // recopié (gardé alors)
                if copy && n > 0 {
                    if let Err(why) = unsafe { audio_plays(&main) } {
                        log(&format!("video export: sound check of the result: {why}"));
                        match unsafe { audio_plays(&p.src) } {
                            Err(src) => log(&format!("video export: the same check fails on the original ({src}): not meaningful here, sound copied as is kept")),
                            Ok(()) => {
                                for (k, x) in temps.iter().skip(1).enumerate() {
                                    let alone = unsafe { audio_plays(x) };
                                    log(&format!("video export: copied track {k} on its own: {}", alone.err().unwrap_or_else(|| "plays".into())));
                                }
                                return Err(format!("audio copy: the sound written does not play ({why})"));
                            }
                        }
                    }
                }
                log("video export: file complete");
                Ok(n)
            });
            match r {
                Ok(_) => break,
                Err(e) if e == CANCELLED => return Err(e),
                // Windows refuse le son recopié, ou le fichier ne se termine pas avec : de nouveau, le
                // son réencodé (comme avant)
                Err(e) if copy && (e.starts_with("audio copy") || e.starts_with("tracks")) => {
                    log(&format!("video export: with the sound copied as is: {e}; again with the sound re-encoded"));
                    copy = false;
                }
                // l'encodeur a gardé le débit du départ : de nouveau, sans
                Err(e) if boost && e.starts_with("boost") => {
                    log(&format!("video export: {e}; again without the higher bitrate for the first image"));
                    boost = false;
                }
                Err(e) if !started && i + 1 < tries.len() => {
                    log(&format!("video export: {} {} could not start ({e}), next try", codec.name(), if hw { "(graphics card allowed)" } else { "(Windows encoder)" }));
                    i += 1;
                }
                Err(e) => return Err(e),
            }
            for t in temps.drain(..) {
                let _ = std::fs::remove_file(t);
            }
        };
        if p.clip {
            mark_clip(&main).map_err(|e| format!("clip mark: {e}"))?;
        }
        // annulé pendant la fin (l'éditeur a peut-être déjà fermé la fenêtre) : rien ne change
        if cancel.load(Ordering::Acquire) {
            return Err(CANCELLED.into());
        }
        match &p.keep {
            Some(k) => {
                // l'original mis de côté, puis la nouvelle version à sa place (sinon il revient)
                rename_retry(&p.dst, k)?;
                hide(k);
                if let Err(e) = rename_retry(&main, &p.dst) {
                    let _ = std::fs::rename(k, &p.dst);
                    return Err(e);
                }
            }
            None => rename_retry(&main, &p.dst)?,
        }
        crate::vdec::make_thumb(&p.dst); // vignette et durée pour la galerie
        Ok(p.dst.clone())
    })();
    for t in &temps {
        let _ = std::fs::remove_file(t);
    }
    r
}

/// Renomme `from` en `to` (remplacé s'il existe). L'original remplacé peut être encore ouvert un
/// instant (lecteurs de l'éditeur qui se ferment) : on réessaie pendant 5 s.
fn rename_retry(from: &Path, to: &Path) -> Result<(), String> {
    let mut tries = 0;
    while let Err(e) = std::fs::rename(from, to) {
        tries += 1;
        if tries > 50 {
            return Err(format!("rename: {e}"));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

/// Fichier caché aussi dans l'Explorateur (le point au début ne suffit pas sous Windows).
fn hide(p: &Path) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{GetFileAttributesW, SetFileAttributesW, FILE_ATTRIBUTE_HIDDEN, INVALID_FILE_ATTRIBUTES};
    let w: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        let a = GetFileAttributesW(w.as_ptr());
        if a != INVALID_FILE_ATTRIBUTES {
            SetFileAttributesW(w.as_ptr(), a | FILE_ATTRIBUTE_HIDDEN);
        }
    }
}

pub(crate) fn hr(what: &'static str) -> impl Fn(windows::core::Error) -> String {
    move |e| format!("{what}: {e}")
}

/// Le format du son décodé : PCM 16 bits, à 44,1 ou 48 kHz (ce que l'encodeur AAC accepte), en stéréo
/// au plus.
pub(crate) unsafe fn pcm_type(r: &IMFSourceReader, s: u32) -> Option<IMFMediaType> {
    let native = r.GetNativeMediaType(s, 0).ok()?;
    let rate = native.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND).unwrap_or(48000);
    let ch = native.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(2);
    let mt = MFCreateMediaType().ok()?;
    mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).ok()?;
    mt.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM).ok()?;
    mt.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16).ok()?;
    mt.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, if rate == 44100 { 44100 } else { 48000 }).ok()?;
    mt.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, ch.clamp(1, 2)).ok()?;
    if r.SetCurrentMediaType(s, None, &mt).is_err() {
        // conversion refusée : PCM 16 bits tel quel
        let _ = mt.DeleteItem(&MF_MT_AUDIO_SAMPLES_PER_SECOND);
        let _ = mt.DeleteItem(&MF_MT_AUDIO_NUM_CHANNELS);
        r.SetCurrentMediaType(s, None, &mt).ok()?;
    }
    r.GetCurrentMediaType(s).ok()
}

/// La piste audio jouée par défaut (la première) se décode-t-elle avec Windows (un premier morceau de
/// son) ? Err : ce qui coince, en détail (pour le journal). Vérifié après une copie du son ; les autres
/// pistes sont écrites de la même façon.
unsafe fn audio_plays(path: &Path) -> Result<(), String> {
    let r = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), None).map_err(|e| format!("not opened ({e})"))?;
    let _ = r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false);
    for s in 0..64u32 {
        match r.GetNativeMediaType(s, 0) {
            Ok(mt) if mt.GetGUID(&MF_MT_MAJOR_TYPE).ok() == Some(MFMediaType_Audio) => {
                if r.SetStreamSelection(s, true).is_err() {
                    return Err(format!("stream {s}: not selectable"));
                }
                if pcm_type(&r, s).is_none() {
                    return Err(format!("stream {s}: no decoder"));
                }
                // ce que rend chaque lecture : drapeaux, taille (pour comprendre un échec)
                let mut seen = Vec::new();
                let mut heard = false;
                for _ in 0..50 {
                    let (mut idx, mut flags, mut ts, mut sample) = (0u32, 0u32, 0i64, None);
                    if let Err(e) = r.ReadSample(s, 0, Some(&mut idx), Some(&mut flags), Some(&mut ts), Some(&mut sample)) {
                        return Err(format!("stream {s}: read error ({e}) after {}", seen.join(" ")));
                    }
                    let len = sample.as_ref().map(|x| x.GetTotalLength().unwrap_or(0));
                    if seen.len() < 6 {
                        seen.push(format!("[stream {idx} flags {flags:#x} at {:.3} s, {len:?} bytes]", ts as f64 / 1e7));
                    }
                    if len.is_some_and(|n| n > 0) {
                        heard = true;
                        break;
                    }
                    if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                        break;
                    }
                }
                if !heard {
                    return Err(format!("stream {s}: no sound decoded: {}", seen.join(" ")));
                }
                return Ok(());
            }
            Err(e) if e.code() == MF_E_INVALIDSTREAMNUMBER => break,
            _ => {}
        }
    }
    Err("no audio stream".into())
}

/// Débit de l'AAC (octets par seconde) : le plus proche au-dessus de celui de la piste d'origine
/// (`src_bps`, bits par seconde), parmi ceux que l'encodeur de Windows accepte (96, 128, 160 ou
/// 192 kb/s). Sans le connaître : 192 kb/s.
pub(crate) fn aac_bytes(src_bps: Option<f64>) -> u32 {
    let Some(need) = src_bps.map(|b| b / 8.0) else { return 24000 };
    [12000, 16000, 20000, 24000].into_iter().find(|&b| b as f64 >= need * 0.95).unwrap_or(24000)
}

pub(crate) unsafe fn aac_type(pcm: &IMFMediaType, bytes: u32) -> windows::core::Result<IMFMediaType> {
    let mt = MFCreateMediaType()?;
    mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
    mt.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC)?;
    mt.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
    mt.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, pcm.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?)?;
    mt.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, pcm.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)?)?;
    mt.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, bytes)?;
    Ok(mt)
}

/// Un fichier MP4 en cours d'écriture (`hw` : l'encodeur de la carte graphique s'il y en a un).
pub(crate) unsafe fn writer(path: &Path, hw: bool) -> windows::core::Result<IMFSinkWriter> {
    let mut attrs = None;
    MFCreateAttributes(&mut attrs, 3)?;
    let attrs = attrs.ok_or_else(windows::core::Error::empty)?;
    attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, hw as u32)?;
    attrs.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
    // pas de blocage par Media Foundation (il peut attendre pour toujours le son quand il n'y en a plus) :
    // on suit l'encodeur nous-mêmes (`keep_up`)
    attrs.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
    MFCreateSinkWriterFromURL(&HSTRING::from(path.as_os_str()), None, &attrs)
}

/// Attend que l'encodeur vidéo suive : pas plus de 60 images en attente (la mémoire reste mesurée quand
/// il est plus lent que le décodage). S'il ne bouge plus du tout pendant 3 s, on n'attend plus (mieux
/// vaut un peu de mémoire qu'un blocage).
/// Attend (une demi-seconde au plus) que l'encodeur ait rendu les `written` images déjà envoyées : un
/// réglage changé ensuite ne vaut que pour les suivantes.
unsafe fn drain(w: &IMFSinkWriter, stream: u32, written: u64) {
    let t0 = Instant::now();
    loop {
        let mut st = MF_SINK_WRITER_STATISTICS { cb: std::mem::size_of::<MF_SINK_WRITER_STATISTICS>() as u32, ..Default::default() };
        if w.GetStatistics(stream, &mut st).is_err() || st.qwNumSamplesEncoded >= written || t0.elapsed() > Duration::from_millis(500) {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

unsafe fn keep_up(w: &IMFSinkWriter, stream: u32, patient: &mut bool) {
    let mut last = u64::MAX;
    let mut since = Instant::now();
    while *patient {
        let mut st = MF_SINK_WRITER_STATISTICS { cb: std::mem::size_of::<MF_SINK_WRITER_STATISTICS>() as u32, ..Default::default() };
        if w.GetStatistics(stream, &mut st).is_err() {
            *patient = false;
            return;
        }
        if st.qwNumSamplesReceived.saturating_sub(st.qwNumSamplesEncoded) <= 60 {
            return;
        }
        if st.qwNumSamplesEncoded != last {
            (last, since) = (st.qwNumSamplesEncoded, Instant::now());
        } else if since.elapsed() > Duration::from_secs(3) {
            log("video export: the encoder stopped taking frames, no more waiting for it");
            *patient = false;
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Un morceau de son (PCM) écrit à l'instant `t` (100 ns).
pub(crate) unsafe fn write_pcm(w: &IMFSinkWriter, stream: u32, data: &[u8], t: i64, dur: i64) -> windows::core::Result<()> {
    let buf = MFCreateMemoryBuffer(data.len() as u32)?;
    let mut p = std::ptr::null_mut();
    buf.Lock(&mut p, None, None)?;
    std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
    buf.Unlock()?;
    buf.SetCurrentLength(data.len() as u32)?;
    let s = MFCreateSample()?;
    s.AddBuffer(&buf)?;
    s.SetSampleTime(t)?;
    s.SetSampleDuration(dur)?;
    w.WriteSample(stream, &s)
}

/// Fondu de 5 ms aux coupes (PCM 16 bits entrelacé, `ch` canaux) : `t` est l'instant du premier
/// échantillon, `a` et `b` le début et la fin du morceau, `fade_in` / `fade_out` s'ils sont des coupes.
pub(crate) fn fade(seg: &mut [u8], ch: usize, rate: f64, t: f64, (a, b): (f64, f64), fade_in: bool, fade_out: bool) {
    const F: f64 = 0.005;
    let n = seg.len() / (2 * ch);
    for j in 0..n {
        let tj = t + j as f64 / rate;
        let mut g = 1.0f64;
        if fade_in {
            g = g.min((tj - a) / F);
        }
        if fade_out {
            g = g.min((b - tj) / F);
        }
        if g >= 1.0 {
            continue;
        }
        let g = g.clamp(0.0, 1.0);
        for c in 0..ch {
            let at = (j * ch + c) * 2;
            let v = i16::from_le_bytes([seg[at], seg[at + 1]]) as f64 * g;
            seg[at..at + 2].copy_from_slice(&(v as i16).to_le_bytes());
        }
    }
}

/// L'image de la vidéo qui commence à `ms` (instant Media Foundation, en ms depuis la première image) :
/// le début connu le plus proche.
fn frame_ms(start: &[u32], ms: f64) -> u32 {
    let i = start.partition_point(|&s| (s as f64) < ms);
    let near = if i == 0 {
        0
    } else if i >= start.len() || ms - start[i - 1] as f64 <= start[i] as f64 - ms {
        i - 1
    } else {
        i
    };
    start.get(near).copied().unwrap_or(0)
}

/// La zone gardée de l'image décodée (`fw` × `fh`) et la taille de sortie, toutes deux paires (les
/// encodeurs le demandent) et d'au moins 16 × 16 : d'après le recadrage et la taille du montage, faits
/// sur les images de l'éditeur (`frame`, en principe la même taille).
fn shape(crop: Option<[u32; 4]>, scale: f32, frame: (u32, u32), (fw, fh): (u32, u32)) -> ([u32; 4], (u32, u32)) {
    let [x, y, w, h] = crop.unwrap_or([0, 0, frame.0, frame.1]);
    let (kx, ky) = (fw as f64 / frame.0.max(1) as f64, fh as f64 / frame.1.max(1) as f64);
    let even = |v: f64| ((v / 2.0).round().max(0.0) as u32) * 2;
    let x = even(x as f64 * kx).min(fw.saturating_sub(16) & !1);
    let y = even(y as f64 * ky).min(fh.saturating_sub(16) & !1);
    let w = even(w as f64 * kx).min((fw - x) & !1).max(16.min(fw & !1));
    let h = even(h as f64 * ky).min((fh - y) & !1).max(16.min(fh & !1));
    let s = (scale as f64).clamp(0.01, 1.0);
    let ow = even(w as f64 * s).min(w).max(16.min(w));
    let oh = even(h as f64 * s).min(h).max(16.min(h));
    ([x, y, w, h], (ow, oh))
}

/// Recopie une image décodée (NV12) dans un échantillon neuf, rangée sans marge : `w` × `h` octets de
/// luminance, puis la moitié pour les couleurs. Le décodeur peut rendre des lignes plus longues que
/// l'image (alignement) et des images plus hautes (1088 lignes pour 1080), ce que des encodeurs refusent.
/// `first` : note dans le journal comment les images arrivent. `reshape` : la zone gardée et la taille de
/// sortie, si l'image est recadrée ou réduite (`nv12.rs`). `paint` : ce qui dessine sur l'image entière
/// avant ça (les annotations visibles à cet instant), avec l'image de travail, gardée d'une fois à l'autre.
/// `turn` : l'image est d'abord tournée d'autant de degrés ; la suite se passe sur l'image droite.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
unsafe fn nv12_sample(s: &IMFSample, (w, h): (usize, usize), turn: u32, stride_hint: usize, first: bool, reshape: Option<([usize; 4], (usize, usize))>, mut paint: Option<(&dyn Fn(&mut [u8]), &mut Vec<u8>)>) -> Result<IMFSample, String> {
    let buf = if s.GetBufferCount().unwrap_or(0) == 1 { s.GetBufferByIndex(0) } else { s.ConvertToContiguousBuffer() }.map_err(hr("video buffer"))?;
    let out_len = reshape.map_or(w * h, |(_, (ow, oh))| ow * oh) * 3 / 2;
    // l'échantillon neuf, rempli directement
    let ob = MFCreateMemoryBuffer(out_len as u32).map_err(hr("video buffer"))?;
    let mut op = std::ptr::null_mut();
    ob.Lock(&mut op, None, None).map_err(hr("video buffer"))?;
    let out = std::slice::from_raw_parts_mut(op, out_len);
    // une ligne de `w` octets à la fois, d'un plan de `rows` lignes de `pitch` octets qui commence à `src`
    let mut copy = |src: *const u8, pitch: usize, len: usize, out: &mut [u8]| -> Result<(), String> {
        let rows = if pitch > 0 { len * 2 / (3 * pitch) } else { 0 };
        if pitch < w || rows < h || len < pitch * (rows + h / 2) {
            return Err(format!("video buffer: {len} bytes, pitch {pitch}, for {w} x {h}"));
        }
        let data = std::slice::from_raw_parts(src, len);
        if first {
            log(&format!("video export: decoded frames {w} x {h}, pitch {pitch}, {rows} rows, {len} bytes"));
        }
        let whole = |out: &mut [u8]| {
            for y in 0..h {
                out[y * w..(y + 1) * w].copy_from_slice(&data[y * pitch..y * pitch + w]);
            }
            let uv = pitch * rows;
            for y in 0..h / 2 {
                out[w * h + y * w..w * h + (y + 1) * w].copy_from_slice(&data[uv + y * pitch..uv + y * pitch + w]);
            }
        };
        if turn != 0 {
            let mut flat = vec![0u8; w * h * 3 / 2];
            whole(&mut flat);
            let mut up = crate::nv12::turned(&flat, w, h, turn);
            let (uw, uh) = if turn % 180 == 90 { (h, w) } else { (w, h) };
            if let Some((draw, _)) = &mut paint {
                draw(&mut up);
            }
            match reshape {
                Some((crop, size)) => crate::nv12::crop_scale(&up, uw, uh, crop, size, out),
                None => out.copy_from_slice(&up),
            }
            return Ok(());
        }
        match (reshape, &mut paint) {
            (Some((crop, size)), Some((draw, work))) => {
                // dessiné sur une copie de l'image entière, puis recadré et réduit avec elle
                work.resize(w * h * 3 / 2, 0);
                whole(work);
                draw(work);
                crate::nv12::crop_scale(work, w, h, crop, size, out);
            }
            (Some((crop, size)), None) => crate::nv12::crop_scale(data, pitch, rows, crop, size, out),
            (None, p) => {
                whole(out);
                if let Some((draw, _)) = p {
                    draw(out);
                }
            }
        }
        Ok(())
    };
    let r = if let Ok(b2) = windows::core::Interface::cast::<IMF2DBuffer2>(&buf) {
        let (mut scan0, mut pitch, mut start, mut len) = (std::ptr::null_mut(), 0i32, std::ptr::null_mut(), 0u32);
        b2.Lock2DSize(MF2DBuffer_LockFlags_Read, &mut scan0, &mut pitch, &mut start, &mut len).map_err(hr("video buffer"))?;
        // depuis la première ligne (le tampon peut commencer un peu avant)
        let skip = (scan0 as usize).saturating_sub(start as usize);
        let r = copy(scan0, pitch.max(0) as usize, (len as usize).saturating_sub(skip), out);
        let _ = b2.Unlock2D();
        r
    } else {
        // tampon d'un seul tenant : les lignes ont la longueur annoncée par le décodeur
        let (mut p, mut len) = (std::ptr::null_mut(), 0u32);
        buf.Lock(&mut p, None, Some(&mut len)).map_err(hr("video buffer"))?;
        let r = copy(p, stride_hint.max(w), len as usize, out);
        let _ = buf.Unlock();
        r
    };
    let _ = ob.Unlock();
    r?;
    ob.SetCurrentLength(out_len as u32).map_err(hr("video buffer"))?;
    let n = MFCreateSample().map_err(hr("video sample"))?;
    n.AddBuffer(&ob).map_err(hr("video sample"))?;
    Ok(n)
}

/// La source ouverte pour l'export : la lecture, le numéro du flux vidéo et son format décodé, et le
/// format décodé de chaque flux audio demandé (None pour un flux qu'on ne sait pas décoder).
struct Source {
    r: IMFSourceReader,
    vs: u32,
    vin: IMFMediaType,
    /// de combien tourner ses images pour les voir droites (vidéo filmée avec un téléphone tenu debout)
    turn: u32,
    pcms: Vec<Option<IMFMediaType>>,
}

/// Ouvre la source : la vidéo décodée en NV12 (ce que les encodeurs prennent) à sa taille et sa cadence,
/// et les flux audio `audio` en PCM 16 bits. Rouverte si la lecture échoue en route.
unsafe fn open_source(src: &Path, audio: &[u32]) -> Result<Source, String> {
    let mut attrs = None;
    MFCreateAttributes(&mut attrs, 1).map_err(hr("attributes"))?;
    let attrs = attrs.ok_or("attributes")?;
    attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1).map_err(hr("attributes"))?;
    let r = MFCreateSourceReaderFromURL(&HSTRING::from(src.as_os_str()), &attrs).map_err(hr("open"))?;
    let _ = r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false);
    // le vrai numéro du flux vidéo : c'est lui que la lecture renvoie avec chaque image
    let vs = video_stream(&r).ok_or("no video stream")?;
    r.SetStreamSelection(vs, true).map_err(hr("video stream"))?;
    let native = r.GetNativeMediaType(vs, 0).map_err(hr("video type"))?;
    let vt = MFCreateMediaType().map_err(hr("video type"))?;
    vt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(hr("video type"))?;
    vt.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12).map_err(hr("video type"))?;
    for key in [&MF_MT_FRAME_SIZE, &MF_MT_FRAME_RATE] {
        if let Ok(v) = native.GetUINT64(key) {
            let _ = vt.SetUINT64(key, v);
        }
    }
    r.SetCurrentMediaType(vs, None, &vt).map_err(hr("decode to NV12"))?;
    let turn = crate::vdec::turn_of(&r, vs);
    if turn != 0 {
        crate::vdec::keep_flat(&r, vs);
    }
    let vin = r.GetCurrentMediaType(vs).map_err(hr("video type"))?;
    let pcms = audio
        .iter()
        .map(|&s| {
            let _ = r.SetStreamSelection(s, true);
            pcm_type(&r, s)
        })
        .collect();
    Ok(Source { r, vs, vin, turn, pcms })
}

/// Va à `secs` (instant Media Foundation) : chaque flux repart de là, la vidéo de l'image clé d'avant.
unsafe fn seek_to(r: &IMFSourceReader, secs: f64) {
    let pos = windows::Win32::System::Com::StructuredStorage::PROPVARIANT::from((secs.max(0.0) * 1e7) as i64);
    let _ = r.SetCurrentPosition(&GUID::zeroed(), &pos);
}

/// Réglages de l'encodeur vidéo : débit moyen (débit variable limité, sinon constant), plafond (`peak` :
/// celui de l'original sur une seconde, ramené au nouveau format), une image clé toutes les `gop`
/// images et une grande mémoire tampon. Sans réglage explicite, certains encodeurs de carte graphique
/// visent une qualité et donnent un fichier deux fois plus lourd. `start` : le débit moyen pour la toute
/// première image, plus haut (voir `boost_rate`), ramené à `bitrate` ensuite (`restore_rate`). Renvoie le
/// plafond donné. Ce que l'encodeur a vraiment pris est noté dans le journal.
unsafe fn rate_control(w: &IMFSinkWriter, stream: u32, bitrate: u32, start: u32, peak: u32, gop: u32) -> u32 {
    let Some(api) = codec_api(w, stream) else {
        log("video export: no encoder settings (rate control left to the encoder)");
        return 0;
    };
    let set = |key: &GUID, v: u32| api.SetValue(key, &VARIANT::from(v)).is_ok();
    let max = peak.max(bitrate.saturating_mul(3) / 2).min(150_000_000);
    let vbr = set(&CODECAPI_AVEncCommonRateControlMode, eAVEncCommonRateControlMode_PeakConstrainedVBR.0 as u32);
    if vbr {
        set(&CODECAPI_AVEncCommonMaxBitRate, max.max(start.saturating_mul(3) / 2).min(150_000_000));
    } else {
        set(&CODECAPI_AVEncCommonRateControlMode, eAVEncCommonRateControlMode_CBR.0 as u32);
    }
    set(&CODECAPI_AVEncCommonMeanBitRate, start);
    set(&CODECAPI_AVEncMPVGOPSize, gop);
    // mémoire tampon : deux secondes au débit le plus haut, pleine dès le départ si l'encodeur le permet
    let buffer = max.max(start).saturating_mul(2);
    let buf_ok = set(&CODECAPI_AVEncCommonBufferSize, buffer);
    let level_ok = set(&CODECAPI_AVEncCommonBufferInLevel, buffer);
    let get = |key: &GUID| api.GetValue(key).ok().and_then(|v| u32::try_from(&v).ok());
    log(&format!(
        "video export: encoder {}, rate control {:?}, mean {:?} kb/s (then {} kb/s), max {:?} kb/s, key frame every {:?} frames, buffer {} ({})",
        encoder_name(w, stream).unwrap_or_else(|| "?".into()),
        get(&CODECAPI_AVEncCommonRateControlMode),
        get(&CODECAPI_AVEncCommonMeanBitRate).map(|b| b / 1000),
        bitrate / 1000,
        get(&CODECAPI_AVEncCommonMaxBitRate).map(|b| b / 1000),
        get(&CODECAPI_AVEncMPVGOPSize),
        buffer / 1000,
        if buf_ok && level_ok { "ok" } else if buf_ok { "size only" } else { "refused" },
    ));
    max
}

/// Les réglages de l'encodeur du flux `stream` (None : il n'en a pas).
unsafe fn codec_api(w: &IMFSinkWriter, stream: u32) -> Option<ICodecAPI> {
    use windows::core::Interface;
    let mut api: *mut core::ffi::c_void = std::ptr::null_mut();
    if w.GetServiceForStream(stream, &GUID::zeroed(), &ICodecAPI::IID, &mut api).is_err() || api.is_null() {
        return None;
    }
    Some(ICodecAPI::from_raw(api))
}

/// Le débit moyen pour la toute première image. Un encodeur de carte graphique démarre « à froid » : à un
/// débit moyen bas (bureau immobile, enregistré en qualité constante), il donnait à la première image une
/// poignée d'octets (une image très floue, nette une dizaine d'images plus loin), alors que les images
/// clés suivantes étaient normales. Le temps de cette image, il reçoit le débit d'une vidéo bien nette de
/// cette taille (12 Mb/s en 1080p à 60 images par seconde : une première image d'environ 50 Ko, comme
/// les images clés qui suivent ; à 5 Mb/s, elle restait un peu floue) ; rien ne change quand le débit
/// visé est déjà au-dessus (sinon les images suivantes, en mouvement, paieraient le surplus).
fn boost_rate(bitrate: u32, (w, h): (u32, u32), fps: f64) -> u32 {
    let sharp = (0.1 * w as f64 * h as f64 * fps).min(150e6) as u32;
    bitrate.max(sharp)
}

/// Ramène le débit moyen à `bitrate` (et le plafond à `max`) après la première image. Err si l'encodeur
/// le refuse ou garde l'autre : le reste de la vidéo serait trop lourd (l'export recommence alors sans).
unsafe fn restore_rate(w: &IMFSinkWriter, stream: u32, bitrate: u32, max: u32) -> Result<(), String> {
    let api = codec_api(w, stream).ok_or("boost: no encoder settings")?;
    if api.SetValue(&CODECAPI_AVEncCommonMeanBitRate, &VARIANT::from(bitrate)).is_err() {
        return Err("boost: the encoder refused to lower its bitrate".into());
    }
    if max > 0 {
        let _ = api.SetValue(&CODECAPI_AVEncCommonMaxBitRate, &VARIANT::from(max));
    }
    let now = api.GetValue(&CODECAPI_AVEncCommonMeanBitRate).ok().and_then(|v| u32::try_from(&v).ok());
    log(&format!("video export: bitrate back to {} kb/s after the first image (encoder: {:?} kb/s)", bitrate / 1000, now.map(|b| b / 1000)));
    match now {
        Some(b) if b != bitrate => Err(format!("boost: the encoder kept {} kb/s", b / 1000)),
        _ => Ok(()),
    }
}

/// Le nom de l'encodeur vidéo (celui de la carte graphique, ou de Windows), pour le journal.
unsafe fn encoder_name(w: &IMFSinkWriter, stream: u32) -> Option<String> {
    use windows::core::Interface;
    let mut t: *mut core::ffi::c_void = std::ptr::null_mut();
    w.GetServiceForStream(stream, &GUID::zeroed(), &IMFTransform::IID, &mut t).ok()?;
    if t.is_null() {
        return None;
    }
    let t = IMFTransform::from_raw(t);
    let a = t.GetAttributes().ok()?;
    let n = a.GetStringLength(&MFT_FRIENDLY_NAME_Attribute).ok()? as usize;
    let mut buf = vec![0u16; n + 1];
    let mut len = 0u32;
    a.GetString(&MFT_FRIENDLY_NAME_Attribute, &mut buf, Some(&mut len)).ok()?;
    Some(String::from_utf16_lossy(&buf[..(len as usize).min(n)]))
}

/// La taille de l'image qu'on voit, pour une image décodée de `decoded` : la zone d'affichage donnée par
/// Media Foundation, sinon la taille annoncée dans le fichier si elle est un peu plus petite (lignes
/// d'arrondi du décodeur), sinon la taille décodée. Toujours paire (NV12).
unsafe fn shown_size(vin: &IMFMediaType, src: &Path, decoded: (u32, u32)) -> (u32, u32) {
    let (dw, dh) = decoded;
    let even = |(w, h): (u32, u32)| (w & !1, h & !1);
    let fits = |(w, h): (u32, u32)| w > 0 && h > 0 && w <= dw && h <= dh && dw - w < 64 && dh - h < 64;
    let mut area = MFVideoArea::default();
    let blob = std::slice::from_raw_parts_mut(&mut area as *mut MFVideoArea as *mut u8, std::mem::size_of::<MFVideoArea>());
    if vin.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, blob, None).is_ok() && area.OffsetX.value == 0 && area.OffsetY.value == 0 {
        let a = (area.Area.cx.max(0) as u32, area.Area.cy.max(0) as u32);
        if fits(a) {
            return even(a);
        }
    }
    match crate::mp4tracks::video_size(src) {
        Some(s) if fits(s) => even(s),
        _ => decoded,
    }
}

/// Le numéro du premier flux vidéo.
unsafe fn video_stream(r: &IMFSourceReader) -> Option<u32> {
    for i in 0..64u32 {
        match r.GetNativeMediaType(i, 0) {
            Ok(mt) if mt.GetGUID(&MF_MT_MAJOR_TYPE).ok() == Some(MFMediaType_Video) => return Some(i),
            Err(e) if e.code() == MF_E_INVALIDSTREAMNUMBER => return None,
            _ => {}
        }
    }
    None
}

/// Une piste audio à exporter : son flux dans la source, son format décodé, et où l'écrire.
struct Track {
    stream: u32,
    rate: f64,
    ch: usize,
    w: IMFSinkWriter,
    out: u32,
    /// où en est la lecture de ce flux (ms depuis la première image), fini
    at: f64,
    done: bool,
    /// vitesse changée : le son passe par l'étirement (même hauteur), écrit à la suite
    stretch: Option<Stretched>,
}

/// Le son d'une piste à une autre vitesse : l'étirement, jusqu'où le son a été donné (secondes du
/// montage, avant la vitesse) et combien d'échantillons sont écrits.
struct Stretched {
    s: crate::stretch::Stretch,
    fed: f64,
    written: u64,
}

/// Vitesse changée : `seg` (PCM 16 bits, `ch` canaux), qui commence à `at` (secondes du montage), passe
/// par l'étirement ; ce qui en sort est écrit à la suite. Un trou dans le son (passage sans paquets) est
/// comblé de silence, pour que le son reste avec l'image.
unsafe fn write_stretched(t: &mut Track, seg: &[u8], at: f64) -> windows::core::Result<()> {
    let (ch, rate) = (t.ch, t.rate);
    let Some(st) = t.stretch.as_mut() else { return Ok(()) };
    let mut skip = 0;
    if at > st.fed + 0.002 {
        st.s.push(&vec![0.0; ((at - st.fed) * rate).round() as usize * ch]);
    } else if at < st.fed - 0.002 {
        // déjà donné (arrondis) : le début est sauté
        skip = (((st.fed - at) * rate).round() as usize * ch * 2).min(seg.len());
    }
    let pcm: Vec<f32> = seg[skip..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
    st.fed = st.fed.max(at) + (seg.len() - skip) as f64 / (2 * ch) as f64 / rate;
    st.s.push(&pcm);
    let mut out = Vec::new();
    st.s.pull(&mut out);
    flush_stretched(t, &out, u64::MAX)
}

/// Écrit le son étiré `out` (au plus jusqu'à `cap` échantillons en tout), à la suite de ce qui l'est déjà.
unsafe fn flush_stretched(t: &mut Track, out: &[f32], cap: u64) -> windows::core::Result<()> {
    let (ch, rate) = (t.ch, t.rate);
    let Some(st) = t.stretch.as_mut() else { return Ok(()) };
    let n = ((out.len() / ch) as u64).min(cap.saturating_sub(st.written)) as usize;
    if n == 0 {
        return Ok(());
    }
    let bytes: Vec<u8> = out[..n * ch].iter().flat_map(|&x| ((x * 32767.0).round().clamp(-32768.0, 32767.0) as i16).to_le_bytes()).collect();
    let ts = (st.written as f64 / rate * 1e7).round() as i64;
    let dur = (n as f64 / rate * 1e7).round() as i64;
    st.written += n as u64;
    write_pcm(&t.w, t.out, &bytes, ts, dur)
}

/// Copie du son : les paquets gardés d'une piste (`packets` : début et durée en secondes, temps du film)
/// et leur place dans le résultat (secondes). `t0` : l'instant de la première image de la vidéo.
pub(crate) fn pick_packets(packets: &[crate::mp4audio::Packet], t0: f64, pieces: &[(u32, u32)]) -> Vec<(usize, f64)> {
    let mut out_at = Vec::with_capacity(pieces.len());
    let mut acc = 0.0f64;
    for &(a, b) in pieces {
        out_at.push(acc);
        acc += (b - a) as f64;
    }
    let mut c = Copied::default();
    packets.iter().enumerate().filter_map(|(k, x)| keep_packet(&mut c, pieces, &out_at, (x.start - t0) * 1000.0, x.dur * 1000.0).map(|at| (k, at / 1000.0))).collect()
}

/// Copie du son : le morceau en cours, et jusqu'où le son est écrit dans le résultat (ms).
#[derive(Default)]
struct Copied {
    piece: usize,
    out: f64,
}

/// Copie du son : garde-t-on le paquet qui commence à `ps` et dure `pd` (ms depuis la première image de
/// la source) ? Renvoie où l'écrire dans le résultat (ms). Les paquets se suivent sans trou : dans chaque
/// morceau, on prend celui qui commence le plus près de là où le son écrit est arrivé, puis les suivants,
/// jusqu'à moins d'un demi-paquet de la fin du morceau. L'écart avec l'image reste sous un demi-paquet
/// (une dizaine de ms), coupe après coupe. Un paquet déjà écrit (relu après un saut) n'est pas repris.
fn keep_packet(c: &mut Copied, pieces: &[(u32, u32)], out_at: &[f64], ps: f64, pd: f64) -> Option<f64> {
    loop {
        let &(a, b) = pieces.get(c.piece)?;
        let (a, b) = (a as f64, b as f64);
        // morceau plein (ou paquet déjà après sa fin) : le suivant
        if out_at[c.piece] + (b - a) - c.out < pd / 2.0 || ps >= b {
            c.piece += 1;
            continue;
        }
        // l'instant de la source qui tombe là où le son écrit est arrivé
        let want = a + (c.out - out_at[c.piece]);
        if ps <= want - pd / 2.0 {
            return None;
        }
        if ps > want + pd / 2.0 {
            // un trou dans le son de la source : on garde le rythme de l'image
            c.out = out_at[c.piece] + (ps - a);
        }
        let at = c.out;
        c.out += pd;
        return Some(at);
    }
}

/// Décode et réencode en `codec` à `bitrate` ; le son aussi si `audio` (sinon : la vidéo seule, le son est
/// recopié à part). `boost` : un débit plus haut pour la toute première image (voir `rate_control`).
/// Écrit le fichier principal (`tmp(0)` : la vidéo et le mélange) et une piste audio de plus par fichier
/// (`tmp(1)`…), notés dans `temps`. `started` : les encodeurs ont démarré (une erreur avant, c'est qu'ils
/// refusent ce format). Renvoie le nombre de pistes audio et la taille des images écrites.
#[allow(clippy::too_many_arguments)]
unsafe fn encode(p: &Plan, codec: Codec, bitrate: u32, hw: bool, audio: bool, boost: bool, tmp: &dyn Fn(usize) -> PathBuf, temps: &mut Vec<PathBuf>, started: &mut bool, progress: &AtomicU32, cancel: &AtomicBool) -> Result<(usize, (u32, u32)), String> {
    crate::vdec::init();
    let order = if audio { crate::vdec::audio_order(&p.src) } else { Vec::new() };
    let Source { mut r, vs, vin, turn, pcms } = open_source(&p.src, &order)?;
    let rate = vin.GetUINT64(&MF_MT_FRAME_RATE).ok().map(|v| ((v >> 32) as u32, v as u32)).filter(|&(n, d)| n > 0 && d > 0).unwrap_or((60, 1));
    let frame_dur = (1e7 * rate.1 as f64 / rate.0 as f64) as i64;
    let decoded = vin.GetUINT64(&MF_MT_FRAME_SIZE).map_err(hr("video size"))?;
    let (dw, dh) = ((decoded >> 32) as u32, (decoded & 0xffff_ffff) as u32);
    // la taille qu'on voit : le décodeur arrondit souvent la hauteur (1088 pour 1080) ; les lignes en
    // plus ne sont pas recopiées
    let (fw, fh) = shown_size(&vin, &p.src, (dw, dh));
    if (fw, fh) != (dw, dh) {
        log(&format!("video export: decoded {dw} x {dh}, kept {fw} x {fh}"));
    }
    // les images décodées, et telles qu'on les voit : l'éditeur travaille sur celles-ci, et le fichier écrit
    // est droit
    let flat = (fw as usize, fh as usize);
    let (fw, fh) = if turn % 180 == 90 { (fh, fw) } else { (fw, fh) };
    if turn != 0 {
        log(&format!("video export: turned by {turn} degrees, {fw} x {fh}"));
    }
    // recadrage et taille de sortie
    let (crop, (ow, oh)) = shape(p.crop, p.scale, p.frame, (fw, fh));
    let reshape = (crop != [0, 0, fw, fh] || (ow, oh) != (fw, fh)).then_some(([crop[0] as usize, crop[1] as usize, crop[2] as usize, crop[3] as usize], (ow as usize, oh as usize)));
    if reshape.is_some() {
        log(&format!("video export: kept {} x {} at {}, {}, written as {ow} x {oh}", crop[2], crop[3], crop[0], crop[1]));
    }
    let (fw, fh) = (fw as usize, fh as usize);
    let size = ((ow as u64) << 32) | oh as u64;
    // vitesse : au ralenti, les images restent plus longtemps (moins d'images par seconde) ; en accéléré,
    // pas plus que l'original (les autres sont sautées)
    let speed = (p.speed as f64).clamp(0.25, 4.0);
    let orate = if speed < 1.0 { (((rate.0 as f64 * speed) * 1000.0).round() as u32, rate.1 * 1000) } else { rate };
    if speed != 1.0 {
        log(&format!("video export: speed x{speed}, {:.1} images per second", orate.0 as f64 / orate.1 as f64));
    }
    // longueur d'une ligne dans les images décodées (si le décodeur la donne)
    let stride_hint = vin.GetUINT32(&MF_MT_DEFAULT_STRIDE).map(|v| (v as i32).unsigned_abs() as usize).unwrap_or(dw as usize);
    // ce que l'encodeur reçoit : des images NV12 rangées sans marge (recopiées une à une, `nv12_sample`)
    let enc_in = (|| -> windows::core::Result<IMFMediaType> {
        let mt = MFCreateMediaType()?;
        mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        mt.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
        mt.SetUINT64(&MF_MT_FRAME_SIZE, size)?;
        mt.SetUINT64(&MF_MT_FRAME_RATE, ((orate.0 as u64) << 32) | orate.1 as u64)?;
        mt.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1u64 << 32) | 1)?;
        mt.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        mt.SetUINT32(&MF_MT_DEFAULT_STRIDE, ow)?;
        mt.SetUINT32(&MF_MT_FIXED_SIZE_SAMPLES, 1)?;
        mt.SetUINT32(&MF_MT_SAMPLE_SIZE, ow * oh * 3 / 2)?;
        mt.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;
        Ok(mt)
    })()
    .map_err(hr("video type"))?;
    // les couleurs de l'original (BT.709, plage limitée pour un enregistrement), à l'entrée et à la sortie
    let colors = [&MF_MT_YUV_MATRIX, &MF_MT_VIDEO_NOMINAL_RANGE, &MF_MT_VIDEO_PRIMARIES, &MF_MT_TRANSFER_FUNCTION];
    for key in colors {
        if let Ok(v) = vin.GetUINT32(key) {
            let _ = enc_in.SetUINT32(key, v);
        }
    }

    // les annotations, dessinées une fois pour toutes dans les couleurs de la vidéo (non dites : BT.709 en
    // HD, BT.601 en dessous, comme Windows)
    let bt601 = match vin.GetUINT32(&MF_MT_YUV_MATRIX) {
        Ok(m) if m == MFVideoTransferMatrix_BT601.0 as u32 => true,
        Ok(m) if m != 0 => false,
        _ => flat.1 < 720,
    };
    let full = vin.GetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE).is_ok_and(|r| r == MFNominalRange_0_255.0 as u32);
    let layers = crate::overlay::layers(&p.notes, p.frame, (fw, fh), crate::overlay::Colors { bt601, full });
    if !p.notes.is_empty() {
        log(&format!("video export: {} annotation(s), {} drawn, BT.{} {}", p.notes.len(), layers.len(), if bt601 { 601 } else { 709 }, if full { "full range" } else { "limited range" }));
    }
    let (mut work, mut notes_on) = (Vec::new(), Vec::new());

    // la vidéo, et le mélange, dans le fichier principal
    let main = tmp(0);
    temps.push(main.clone());
    let w = writer(&main, hw).map_err(hr("writer"))?;
    let vout = MFCreateMediaType().map_err(hr("video out"))?;
    (|| -> windows::core::Result<()> {
        vout.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        vout.SetGUID(&MF_MT_SUBTYPE, &codec.guid())?;
        vout.SetUINT32(&MF_MT_AVG_BITRATE, bitrate)?;
        vout.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        vout.SetUINT64(&MF_MT_FRAME_SIZE, size)?;
        vout.SetUINT64(&MF_MT_FRAME_RATE, ((orate.0 as u64) << 32) | orate.1 as u64)?;
        vout.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1u64 << 32) | 1)?;
        if codec == Codec::H264 {
            vout.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
        }
        for key in colors {
            if let Ok(v) = vin.GetUINT32(key) {
                vout.SetUINT32(key, v)?;
            }
        }
        Ok(())
    })()
    .map_err(hr("video out"))?;
    let vi = w.AddStream(&vout).map_err(hr("video encoder"))?;
    // une image clé toutes les 2 secondes, comme les enregistrements : l'éditeur s'y déplace vite
    let mut params = None;
    let _ = MFCreateAttributes(&mut params, 2);
    if let Some(pa) = &params {
        let _ = pa.SetUINT32(&CODECAPI_AVEncMPVGOPSize, ((orate.0 as f64 / orate.1 as f64) * 2.0).round().max(1.0) as u32);
        let _ = pa.SetUINT32(&CODECAPI_AVEncCommonMeanBitRate, bitrate);
    }
    if w.SetInputMediaType(vi, &enc_in, params.as_ref()).is_err() {
        w.SetInputMediaType(vi, &enc_in, None).map_err(hr("video encoder input"))?;
    }
    // le plafond : celui de l'original sur une seconde, au même rapport que le débit moyen (autre format)
    let src_avg = crate::mp4tracks::video_bitrate(&p.src).unwrap_or(0) as f64;
    let peak = match crate::mp4tracks::video_peak_bitrate(&p.src) {
        Some(pk) if src_avg > 0.0 => (pk as f64 * bitrate as f64 / src_avg * 1.1).min(150e6) as u32,
        _ => 0,
    };
    let fps = orate.0 as f64 / orate.1 as f64;
    let start = if boost { boost_rate(bitrate, (ow, oh), fps) } else { bitrate };
    let max = rate_control(&w, vi, bitrate, start, peak, (fps * 2.0).round().max(1.0) as u32);
    // le débit de la première image (et de la première après chaque coupe), à ramener ensuite : les
    // images que l'encodeur doit avoir rendues pour ça, et celles envoyées depuis
    let mut boosted = (start != bitrate && max > 0).then_some((1u64, 0u32));
    // images envoyées à l'encodeur, morceau de la dernière, places des coupes dans le résultat ; en
    // accéléré, la place de la prochaine image gardée (100 ns)
    let (mut written, mut last_piece, mut cuts, mut next_slot) = (0u64, None::<usize>, Vec::new(), 0i64);

    // les pistes audio dans l'ordre du fichier : la première avec la vidéo, chacune des autres à part
    let mut tracks: Vec<Track> = Vec::new();
    // le débit de chaque piste d'origine (dans l'ordre du fichier) : le son exporté n'en prend pas plus
    // qu'il ne faut (un micro presque muet à 192 kb/s pesait plus que l'image)
    let src_audio = crate::mp4tracks::audio_tracks(&p.src, 3000).filter(|f| f.len() == order.len());
    for (k, (&s, pcm)) in order.iter().zip(pcms).enumerate() {
        let Some(pcm) = pcm else {
            log(&format!("video export: audio stream {s} not decodable, left out"));
            let _ = r.SetStreamSelection(s, false);
            continue;
        };
        let (aw, path) = if tracks.is_empty() {
            (w.clone(), None)
        } else {
            let path = tmp(tracks.len());
            (writer(&path, hw).map_err(hr("audio writer"))?, Some(path))
        };
        if let Some(path) = path {
            temps.push(path);
        }
        let sr = pcm.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND).unwrap_or(48000) as f64;
        // un paquet AAC : 1024 échantillons
        let src_bps = src_audio.as_ref().and_then(|f| f.get(k)).map(|t| &t.1).filter(|s| !s.is_empty()).map(|s| s.iter().map(|&x| x as f64).sum::<f64>() / s.len() as f64 * 8.0 * sr / 1024.0);
        let bytes = aac_bytes(src_bps);
        log(&format!("video export: audio track {k}: source {:.0} kb/s, exported at {} kb/s", src_bps.unwrap_or(0.0) / 1000.0, bytes * 8 / 1000));
        let out = aw.AddStream(&aac_type(&pcm, bytes).map_err(hr("audio out"))?).map_err(hr("audio encoder"))?;
        aw.SetInputMediaType(out, &pcm, None).map_err(hr("audio encoder input"))?;
        let rate = pcm.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND).map_err(hr("audio type"))? as f64;
        let ch = pcm.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).map_err(hr("audio type"))?.max(1) as usize;
        let stretch = (speed != 1.0).then(|| Stretched { s: crate::stretch::Stretch::new(ch, rate as u32, speed), fed: 0.0, written: 0 });
        tracks.push(Track { stream: s, rate, ch, w: aw, out, at: f64::MIN, done: false, stretch });
    }
    w.BeginWriting().map_err(hr("begin"))?;
    for t in tracks.iter().skip(1) {
        t.w.BeginWriting().map_err(hr("begin audio"))?;
    }
    log(&format!(
        "video export: {} at {} kb/s, {} fps, {} audio track(s), {} piece(s)",
        codec.name(),
        bitrate / 1000,
        rate.0 as f64 / rate.1 as f64,
        tracks.len(),
        p.pieces.len()
    ));

    // où commence chaque morceau dans le résultat (ms)
    let mut out_at = Vec::with_capacity(p.pieces.len());
    let mut acc = 0.0f64;
    for &(a, b) in &p.pieces {
        out_at.push(acc);
        acc += (b - a) as f64;
    }
    let out_total = acc.max(1.0);
    let end = p.pieces.last().map_or(0, |x| x.1) as f64;
    let secs = |ms: f64| p.t0 + ms / 1000.0;
    // les sauts au-dessus des longs passages enlevés : toujours plus loin (après un saut, le décodage
    // repart de l'image clé d'avant, encore dans le passage enlevé : il ne faut pas y ressauter)
    let mut sought = f64::MIN;
    let mut seeks = true;
    // un long passage enlevé au début : on va directement un peu avant le premier morceau
    if p.pieces[0].0 > 3000 {
        sought = p.pieces[0].0 as f64 - 1000.0;
        seek_to(&r, secs(sought));
    }
    let mut last_v = -1i64;
    // dernière image vidéo déjà traitée (ms) : après une reprise, ce qui est déjà écrit est sauté
    let mut v_at = f64::MIN;
    let mut video_done = false;
    let mut patient = true;
    // lectures échouées, et où en était la vidéo la dernière fois
    let (mut errors, mut err_at) = (0u32, f64::MIN);
    // le son du fichier principal fini avant la vidéo : on le dit au fichier une fois par seconde (il
    // n'attend pas la suite pour ranger la vidéo)
    let mut ticked = i64::MIN;
    loop {
        if cancel.load(Ordering::Acquire) {
            return Err(CANCELLED.into());
        }
        let (mut idx, mut flags, mut ts, mut sample) = (0u32, 0u32, 0i64, None);
        if let Err(e) = r.ReadSample(MF_SOURCE_READER_ANY_STREAM.0 as u32, 0, Some(&mut idx), Some(&mut flags), Some(&mut ts), Some(&mut sample)) {
            // Windows n'arrive pas à lire la suite (fichier abîmé à cet endroit, fin mal fermée…) : la
            // visionneuse s'arrête simplement là ; ici on rouvre le fichier et on reprend juste après
            let audio: Vec<String> = tracks.iter().map(|t| if t.done { "done".into() } else { format!("{:.0}", t.at) }).collect();
            log(&format!("video export: read error ({e}), video at {v_at:.0} ms of {end:.0}, audio at [{}]", audio.join(", ")));
            if video_done || v_at >= end - 1000.0 {
                // presque tout est écrit : on s'arrête là (comme la visionneuse)
                log("video export: stopping there, the edit is almost entirely written");
                break;
            }
            errors = if v_at > err_at + 1.0 { 1 } else { errors + 1 };
            if errors > 3 || last_v < 0 && errors > 1 {
                return Err(format!("read: {e}"));
            }
            // on repart du flux le moins avancé (ce qui est déjà écrit sera sauté) ; au même endroit une
            // deuxième fois, un peu plus loin que la vidéo (le passage abîmé est perdu)
            let behind = tracks.iter().filter(|t| !t.done).map(|t| t.at).fold(v_at, f64::min).max(0.0);
            let past = if errors >= 2 { v_at.max(0.0) + 1000.0 * (errors - 1) as f64 } else { behind };
            err_at = v_at;
            drop(r);
            let pending: Vec<u32> = tracks.iter().filter(|t| !t.done).map(|t| t.stream).collect();
            let Source { r: nr, pcms: types, .. } = open_source(&p.src, &pending)?;
            if types.iter().any(Option::is_none) {
                return Err("read: audio not decodable after reopening".into());
            }
            for t in tracks.iter().filter(|t| t.done) {
                let _ = nr.SetStreamSelection(t.stream, false);
            }
            r = nr;
            seeks = errors < 2; // les sauts au-dessus des passages enlevés sont peut-être en cause
            seek_to(&r, secs(past));
            sought = past;
            continue;
        }
        let eos = flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0;
        let ms = (ts as f64 / 1e7 - p.t0) * 1000.0;
        if idx == vs {
            video_done |= eos;
            if let Some(s) = sample.filter(|_| !video_done) {
                let f = frame_ms(&p.start, ms);
                if f as f64 >= end {
                    // après le dernier morceau : la vidéo est finie
                    video_done = true;
                } else if (f as f64) <= v_at {
                    // déjà écrite (reprise après une erreur de lecture)
                } else if let Some(i) = p.pieces.iter().position(|&(a, b)| f >= a && f < b) {
                    v_at = f as f64;
                    // l'instant exact (le rythme des images est gardé), décalé là où le morceau commence
                    let out = out_at[i] + (ms - p.pieces[i].0 as f64);
                    let t = ((out / speed * 1e4).round() as i64).max(last_v + 1).max(0);
                    let d = s.GetSampleDuration().ok().filter(|&d| d > 0).unwrap_or(frame_dur);
                    let d = if speed > 1.0 { frame_dur } else { (d as f64 / speed).round() as i64 };
                    // en accéléré : une image par place de l'original (60 par seconde pour une vidéo à
                    // 60), la plus proche ; les autres sont sautées
                    if speed > 1.0 && last_v >= 0 && t + frame_dur / 2 < next_slot {
                        progress.store(((out / out_total) * 1000.0).clamp(0.0, 999.0) as u32, Ordering::Release);
                        continue;
                    }
                    next_slot = next_slot.max(t) + frame_dur;
                    // première image après une coupe : l'image change d'un coup, mais un encodeur à
                    // débit constant n'a pour elle que les octets d'une image ordinaire (très floue
                    // pendant un instant). Comme la toute première : une image clé, et le débit d'une
                    // vidéo nette le temps de cette image (les images d'avant sorties de l'encodeur
                    // d'abord, pour que ça ne vaille que pour elle)
                    let cut = last_piece.is_some_and(|lp| lp != i);
                    last_piece = Some(i);
                    if cut {
                        drain(&w, vi, written);
                        if let Some(api) = codec_api(&w, vi) {
                            let key = api.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &VARIANT::from(1u32)).is_ok();
                            let up = start != bitrate && max > 0 && api.SetValue(&CODECAPI_AVEncCommonMeanBitRate, &VARIANT::from(start)).is_ok();
                            if up {
                                let _ = api.SetValue(&CODECAPI_AVEncCommonMaxBitRate, &VARIANT::from(max.max(start.saturating_mul(3) / 2).min(150_000_000)));
                                boosted = Some((written + 1, 0));
                            }
                            log(&format!("video export: cut at {out:.0} ms: key frame {}, {} kb/s for it", if key { "forced" } else { "refused" }, if up { start } else { bitrate } / 1000));
                        }
                        cuts.push(written as usize);
                    }
                    // une annotation apparaît ou disparaît : un peu plus de débit le temps de quelques
                    // images (ou du fondu), sinon un texte resterait flou un instant dans une vidéo légère
                    let on = crate::overlay::visible(&layers, f);
                    if on != notes_on && !cut && written > 0 && boosted.is_none() && start != bitrate && max > 0 {
                        let n = if p.notes.iter().any(|n| n.fade) { (fps * 0.25).ceil() as u64 } else { 8 };
                        if codec_api(&w, vi).is_some_and(|api| api.SetValue(&CODECAPI_AVEncCommonMeanBitRate, &VARIANT::from(bitrate.saturating_mul(4).min(start))).is_ok()) {
                            boosted = Some((written + n, 0));
                        }
                    }
                    notes_on = on;
                    let paint = |im: &mut [u8]| crate::overlay::draw(&layers, f, speed as f32, im, (fw, fh));
                    let paint = (!notes_on.is_empty()).then_some((&paint as &dyn Fn(&mut [u8]), &mut work));
                    let n = nv12_sample(&s, flat, turn, stride_hint, last_v < 0, reshape, paint)?;
                    n.SetSampleTime(t).map_err(hr("video sample"))?;
                    n.SetSampleDuration(d).map_err(hr("video sample"))?;
                    if cut {
                        n.SetUINT32(&MFSampleExtension_CleanPoint, 1).map_err(hr("video sample"))?;
                    }
                    if last_v < 0 {
                        n.SetUINT32(&MFSampleExtension_CleanPoint, 1).map_err(hr("video sample"))?;
                        let key = s.GetUINT32(&MFSampleExtension_CleanPoint).unwrap_or(0);
                        log(&format!("video export: first frame written: source {ms:.1} ms (frame at {f} ms), decoded as key frame: {key}"));
                    }
                    last_v = t;
                    w.WriteSample(vi, &n).map_err(hr("encode video"))?;
                    written += 1;
                    // l'encodeur a pris la première image : il a bien démarré (une erreur avant, et on
                    // essaie autrement)
                    *started = true;
                    keep_up(&w, vi, &mut patient);
                    // l'image au débit plus haut encodée (ou trente envoyées depuis, au cas où l'encodeur
                    // en garde d'avance) : le débit visé, pour la suite
                    if let Some((need, k)) = boosted.as_mut() {
                        *k += 1;
                        let mut st = MF_SINK_WRITER_STATISTICS { cb: std::mem::size_of::<MF_SINK_WRITER_STATISTICS>() as u32, ..Default::default() };
                        let encoded = w.GetStatistics(vi, &mut st).is_ok() && st.qwNumSamplesEncoded >= *need;
                        if encoded || *k >= 30 {
                            boosted = None;
                            restore_rate(&w, vi, bitrate, max)?;
                        }
                    }
                    if let Some(mix) = tracks.first().filter(|m| m.done) {
                        if t - ticked >= 10_000_000 {
                            let _ = w.SendStreamTick(mix.out, t);
                            ticked = t;
                        }
                    }
                    progress.store(((out / out_total) * 1000.0).clamp(0.0, 999.0) as u32, Ordering::Release);
                } else if let Some(&(na, _)) = p.pieces.iter().find(|x| x.0 as f64 > ms) {
                    v_at = v_at.max(f as f64);
                    // dans un long passage enlevé : on saute au morceau suivant, une fois le son du
                    // morceau d'avant entièrement lu
                    let prev_end = p.pieces.iter().rev().find(|x| (x.1 as f64) <= ms).map_or(0.0, |x| x.1 as f64);
                    let target = na as f64 - 1000.0;
                    if seeks && na as f64 - ms > 3000.0 && target > sought + 1.0 && tracks.iter().all(|t| t.done || t.at >= prev_end) {
                        sought = target;
                        seek_to(&r, secs(target));
                    }
                }
            }
        } else if let Some(t) = tracks.iter_mut().find(|t| t.stream == idx) {
            t.done |= eos;
            if let Some(s) = sample.filter(|_| !t.done) {
                let buf = s.ConvertToContiguousBuffer().map_err(hr("audio buffer"))?;
                let (mut ptr, mut len) = (std::ptr::null_mut(), 0u32);
                buf.Lock(&mut ptr, None, Some(&mut len)).map_err(hr("audio buffer"))?;
                let data = std::slice::from_raw_parts(ptr, len as usize).to_vec();
                let _ = buf.Unlock();
                let ba = 2 * t.ch;
                let frames = data.len() / ba;
                let t_start = ts as f64 / 1e7;
                let t_end = t_start + frames as f64 / t.rate;
                // déjà écrit jusque-là (reprise après une erreur de lecture, ou relu après un saut)
                let done_to = secs(t.at);
                for (i, &(a, b)) in p.pieces.iter().enumerate() {
                    let (pa, pb) = (secs(a as f64).max(done_to), secs(b as f64));
                    if t_end <= pa || t_start >= pb {
                        continue;
                    }
                    let f0 = (((pa - t_start) * t.rate).round().max(0.0) as usize).min(frames);
                    let f1 = (((pb - t_start) * t.rate).round().max(0.0) as usize).min(frames);
                    if f1 <= f0 {
                        continue;
                    }
                    let mut seg = data[f0 * ba..f1 * ba].to_vec();
                    let first = t_start + f0 as f64 / t.rate;
                    let a_s = secs(a as f64);
                    // fondu aux coupes, pas au tout début ni à la toute fin de la vidéo
                    fade(&mut seg, t.ch, t.rate, first, (a_s, pb), a > 0, b < p.total);
                    let out = out_at[i] / 1000.0 + (first - a_s);
                    if t.stretch.is_some() {
                        write_stretched(t, &seg, out).map_err(hr("encode audio"))?;
                        continue;
                    }
                    let dur = ((f1 - f0) as f64 / t.rate * 1e7) as i64;
                    write_pcm(&t.w, t.out, &seg, (out * 1e7).round().max(0.0) as i64, dur).map_err(hr("encode audio"))?;
                }
                t.at = t.at.max((t_end - p.t0) * 1000.0);
                if t.at >= end {
                    t.done = true;
                }
            }
        }
        if video_done && tracks.iter().all(|t| t.done) {
            break;
        }
    }
    // le son étiré : la fin, retenue par l'étirement (un peu de silence la pousse dehors), pas plus long
    // que le montage à cette vitesse
    let len_s = out_total / 1000.0;
    for t in tracks.iter_mut().filter(|t| t.stretch.is_some()) {
        let cap = (len_s / speed * t.rate).round() as u64;
        let mut out = Vec::new();
        if let Some(st) = t.stretch.as_mut() {
            let gap = (len_s - st.fed).max(0.0) + 0.1;
            st.s.push(&vec![0.0; (gap * t.rate) as usize * t.ch]);
            st.s.pull(&mut out);
        }
        flush_stretched(t, &out, cap).map_err(hr("encode audio"))?;
    }
    progress.store(1000, Ordering::Release);
    drop(r);
    log("video export: all frames sent, finishing the file");
    w.Finalize().map_err(hr("finalize"))?;
    // (dans le journal : l'image de chaque coupe)
    if !cuts.is_empty() {
        if let Some(sizes) = crate::mp4tracks::video_frame_sizes(&tmp(0)) {
            let at: Vec<String> = cuts.iter().filter_map(|&c| sizes.get(c)).map(|b| format!("{:.1}", *b as f64 / 1000.0)).collect();
            log(&format!("video export: frames after the cuts {} KB", at.join(", ")));
        }
    }
    for t in tracks.iter().skip(1) {
        t.w.Finalize().map_err(hr("finalize audio"))?;
    }
    Ok((tracks.len(), (ow, oh)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_shape() {
        // rien de changé
        assert_eq!(shape(None, 1.0, (1920, 1080), (1920, 1080)), ([0, 0, 1920, 1080], (1920, 1080)));
        // 720p
        assert_eq!(shape(None, 720.0 / 1080.0, (1920, 1080), (1920, 1080)), ([0, 0, 1920, 1080], (1280, 720)));
        // recadrage impair : arrondi pair, dans l'image
        let ([x, y, w, h], (ow, oh)) = shape(Some([101, 33, 607, 1047]), 1.0, (1920, 1080), (1920, 1080));
        assert!(x % 2 == 0 && y % 2 == 0 && w % 2 == 0 && h % 2 == 0 && ow == w && oh == h);
        assert!(x + w <= 1920 && y + h <= 1080 && (w as i32 - 607).abs() <= 2 && (h as i32 - 1047).abs() <= 2);
        // un recadrage qui déborderait (arrondi au bord) reste dans l'image
        let ([x, y, w, h], _) = shape(Some([1913, 1075, 7, 5]), 1.0, (1920, 1080), (1920, 1080));
        assert!(x + w <= 1920 && y + h <= 1080 && w >= 16 && h >= 16, "{x} {y} {w} {h}");
        // éditeur et vidéo décodée de tailles différentes : le recadrage suit
        assert_eq!(shape(Some([480, 270, 960, 540]), 1.0, (1920, 1080), (960, 540)).0, [240, 136, 480, 270]);
        // une largeur impaire (écran de 1366 × 768 filmé en 1365) : paire en sortie
        assert_eq!(shape(None, 1.0, (1365, 768), (1365, 768)), ([0, 0, 1364, 768], (1364, 768)));
        // 9:16 réduit en 720 de haut
        let (_, (ow, oh)) = shape(Some([656, 0, 608, 1080]), 720.0 / 1080.0, (1920, 1080), (1920, 1080));
        assert_eq!((ow, oh), (406, 720));
    }

    /// Les paquets d'une source (début, durée, ms) : un toutes les 1024/48000 s, décalés de `off`.
    fn packets(n: usize, off: f64) -> Vec<(f64, f64)> {
        let pd = 1_024_000.0 / 48000.0;
        (0..n).map(|k| (off + k as f64 * pd, pd)).collect()
    }

    fn out_at(pieces: &[(u32, u32)]) -> Vec<f64> {
        let mut acc = 0.0;
        pieces.iter().map(|&(a, b)| { let o = acc; acc += (b - a) as f64; o }).collect()
    }

    /// (début dans la source, position dans le résultat) de chaque paquet gardé.
    fn run(pieces: &[(u32, u32)], src: &[(f64, f64)]) -> Vec<(f64, f64)> {
        let oa = out_at(pieces);
        let mut c = Copied::default();
        src.iter().filter_map(|&(ps, pd)| keep_packet(&mut c, pieces, &oa, ps, pd).map(|at| (ps, at))).collect()
    }

    /// Chaque paquet gardé tombe dans le résultat à moins d'un demi-paquet de sa place exacte, et ils
    /// se suivent sans trou ni chevauchement.
    fn check(pieces: &[(u32, u32)], kept: &[(f64, f64)], pd: f64) {
        let oa = out_at(pieces);
        for w in kept.windows(2) {
            assert!((w[1].1 - w[0].1 - pd).abs() < 1e-6, "contiguous {:?}", w);
            assert!(w[1].0 > w[0].0, "source order");
        }
        for &(ps, at) in kept {
            let i = pieces.iter().position(|&(a, b)| ps + pd / 2.0 > a as f64 && ps < b as f64).expect("inside a piece");
            let exact = oa[i] + (ps - pieces[i].0 as f64);
            assert!((at - exact).abs() <= pd / 2.0 + 1e-6, "drift {} at {}", at - exact, ps);
        }
        let total: f64 = pieces.iter().map(|&(a, b)| (b - a) as f64).sum();
        let end = kept.last().map_or(0.0, |k| k.1 + pd);
        assert!((end - total).abs() <= pd / 2.0 + 1e-6, "length {} vs {}", end, total);
    }

    #[test]
    fn trim_keeps_whole_packets_in_sync() {
        let pd = 1_024_000.0 / 48000.0;
        let src = packets(1000, -3.0);
        let p = [(1000, 5000)];
        let k = run(&p, &src);
        check(&p, &k, pd);
        assert!((k[0].0 - 1000.0).abs() <= pd / 2.0);
        assert_eq!(k[0].1, 0.0);
    }

    #[test]
    fn several_pieces_never_drift() {
        let pd = 1_024_000.0 / 44100.0;
        let src: Vec<(f64, f64)> = (0..3000).map(|k| (7.0 + k as f64 * pd, pd)).collect();
        let p = [(0, 1234), (2000, 2011), (2500, 9999), (10007, 10500), (20000, 30000), (40000, 60000)];
        let k = run(&p, &src);
        check(&p, &k, pd);
    }

    #[test]
    fn packets_read_again_after_a_seek_are_not_repeated() {
        let pd = 1_024_000.0 / 48000.0;
        let src = packets(600, 0.0);
        // lus jusqu'à 200, puis relus depuis 150 (saut en arrière), puis la suite
        let mut feed: Vec<(f64, f64)> = src[..200].to_vec();
        feed.extend_from_slice(&src[150..]);
        let p = [(500, 3000), (6000, 9000)];
        let k = run(&p, &feed);
        check(&p, &k, pd);
        assert_eq!(k, run(&p, &src));
    }

    #[test]
    fn a_tiny_piece_gets_no_packet() {
        let pd = 1_024_000.0 / 48000.0;
        let p = [(0, 1000), (2000, 2005), (3000, 4000)];
        let k = run(&p, &packets(400, 0.0));
        assert!(k.iter().all(|&(ps, _)| !(1500.0..2500.0).contains(&ps)));
        let n = k.len() as f64 * pd;
        assert!((n - 2005.0).abs() <= pd);
    }

    #[test]
    fn a_hole_in_the_source_keeps_the_picture_rhythm() {
        let mut src = packets(500, 0.0);
        src.drain(100..110); // 10 paquets perdus
        let p = [(0, 8000)];
        let k = run(&p, &src);
        for &(ps, at) in &k {
            assert!((ps - at).abs() < 1e-6);
        }
    }

    #[test]
    fn nothing_after_the_last_piece() {
        let p = [(100, 400)];
        let k = run(&p, &packets(100, 0.0));
        assert!(k.iter().all(|&(ps, _)| ps < 400.0));
    }
}

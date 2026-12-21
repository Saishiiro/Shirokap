//! Export d'une vidéo modifiée dans l'éditeur. Seules les images des morceaux gardés sont écrites, à
//! l'image près : la vidéo est décodée puis réencodée par Media Foundation, avec l'encodeur de la carte
//! graphique s'il y en a un (sinon celui de Windows), au même débit que l'original (même qualité). Le son
//! est coupé à l'échantillon près, avec un fondu de 5 ms à chaque coupe (pas de « clic »).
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
    Win32::{Media::MediaFoundation::*, System::Com::CoTaskMemFree},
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
    (base * k).clamp(500_000.0, 150_000_000.0) as u32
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
}

pub fn start(plan: Plan) -> Job {
    let progress = Arc::new(AtomicU32::new(0));
    let cancel = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let (p, c) = (progress.clone(), cancel.clone());
    std::thread::spawn(move || {
        thread_role("video export");
        let t = Instant::now();
        let r = run(&plan, &p, &c);
        match &r {
            Ok(_) => log(&format!("video export: done in {:.1} s", t.elapsed().as_secs_f32())),
            Err(e) if e == CANCELLED => log("video export: cancelled"),
            Err(e) => log(&format!("video export: failed: {e}")),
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
        let mut n_audio = 0;
        for (i, &(codec, bitrate, hw)) in tries.iter().enumerate() {
            // (dans le journal, pour comprendre un résultat inattendu)
            log(&format!(
                "video export: {} {} at {} kb/s (source {} kb/s), {} piece(s), first frame at {:.3} s{}",
                codec.name(),
                if hw { "(graphics card allowed)" } else { "(Windows encoder)" },
                bitrate / 1000,
                crate::mp4tracks::video_bitrate(&p.src).unwrap_or(0) / 1000,
                p.pieces.len(),
                p.t0,
                if p.clip { ", clip" } else { "" }
            ));
            let mut started = false;
            match unsafe { encode(p, codec, bitrate, hw, &tmp, &mut temps, &mut started, progress, cancel) } {
                Ok(n) => {
                    n_audio = n;
                    break;
                }
                Err(e) if !started && i + 1 < tries.len() && e != CANCELLED => {
                    log(&format!("video export: {} {} could not start ({e}), next try", codec.name(), if hw { "(graphics card allowed)" } else { "(Windows encoder)" }));
                    for t in temps.drain(..) {
                        let _ = std::fs::remove_file(t);
                    }
                }
                Err(e) => return Err(e),
            }
        }
        let main = tmp(0);
        // les pistes séparées (son du PC, micro) : ajoutées après le mélange
        let extras: Vec<&Path> = temps.iter().skip(1).map(PathBuf::as_path).collect();
        crate::mp4join::add_tracks(&main, &extras).map_err(|e| format!("tracks: {e}"))?;
        if n_audio > 1 {
            crate::mp4tracks::first_audio_only(&main).map_err(|e| format!("tracks: {e}"))?;
        }
        if p.clip {
            mark_clip(&main).map_err(|e| format!("clip mark: {e}"))?;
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

fn hr(what: &'static str) -> impl Fn(windows::core::Error) -> String {
    move |e| format!("{what}: {e}")
}

/// Le format du son décodé : PCM 16 bits, à 44,1 ou 48 kHz (ce que l'encodeur AAC accepte), en stéréo
/// au plus.
unsafe fn pcm_type(r: &IMFSourceReader, s: u32) -> Option<IMFMediaType> {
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

/// AAC à 192 kb/s, pour un son décodé en `pcm`.
/// Débit de l'AAC (octets par seconde) : le plus proche au-dessus de celui de la piste d'origine
/// (`src_bps`, bits par seconde), parmi ceux que l'encodeur de Windows accepte (96, 128, 160 ou
/// 192 kb/s). Sans le connaître : 192 kb/s.
fn aac_bytes(src_bps: Option<f64>) -> u32 {
    let Some(need) = src_bps.map(|b| b / 8.0) else { return 24000 };
    [12000, 16000, 20000, 24000].into_iter().find(|&b| b as f64 >= need * 0.95).unwrap_or(24000)
}

unsafe fn aac_type(pcm: &IMFMediaType, bytes: u32) -> windows::core::Result<IMFMediaType> {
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
unsafe fn writer(path: &Path, hw: bool) -> windows::core::Result<IMFSinkWriter> {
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
unsafe fn write_pcm(w: &IMFSinkWriter, stream: u32, data: &[u8], t: i64, dur: i64) -> windows::core::Result<()> {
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
fn fade(seg: &mut [u8], ch: usize, rate: f64, t: f64, (a, b): (f64, f64), fade_in: bool, fade_out: bool) {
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

/// Recopie une image décodée (NV12) dans un échantillon neuf, rangée sans marge : `w` × `h` octets de
/// luminance, puis la moitié pour les couleurs. Le décodeur peut rendre des lignes plus longues que
/// l'image (alignement) et des images plus hautes (1088 lignes pour 1080), ce que des encodeurs refusent.
/// `first` : note dans le journal comment les images arrivent.
unsafe fn nv12_sample(s: &IMFSample, w: usize, h: usize, stride_hint: usize, first: bool) -> Result<IMFSample, String> {
    let buf = if s.GetBufferCount().unwrap_or(0) == 1 { s.GetBufferByIndex(0) } else { s.ConvertToContiguousBuffer() }.map_err(hr("video buffer"))?;
    let out_len = w * h * 3 / 2;
    // l'échantillon neuf, rempli directement
    let ob = MFCreateMemoryBuffer(out_len as u32).map_err(hr("video buffer"))?;
    let mut op = std::ptr::null_mut();
    ob.Lock(&mut op, None, None).map_err(hr("video buffer"))?;
    let out = std::slice::from_raw_parts_mut(op, out_len);
    // une ligne de `w` octets à la fois, d'un plan de `rows` lignes de `pitch` octets qui commence à `src`
    let copy = |src: *const u8, pitch: usize, len: usize, out: &mut [u8]| -> Result<(), String> {
        let rows = if pitch > 0 { len * 2 / (3 * pitch) } else { 0 };
        if pitch < w || rows < h || len < pitch * (rows + h / 2) {
            return Err(format!("video buffer: {len} bytes, pitch {pitch}, for {w} x {h}"));
        }
        let data = std::slice::from_raw_parts(src, len);
        for y in 0..h {
            out[y * w..(y + 1) * w].copy_from_slice(&data[y * pitch..y * pitch + w]);
        }
        let uv = pitch * rows;
        for y in 0..h / 2 {
            out[w * h + y * w..w * h + (y + 1) * w].copy_from_slice(&data[uv + y * pitch..uv + y * pitch + w]);
        }
        if first {
            log(&format!("video export: decoded frames {w} x {h}, pitch {pitch}, {rows} rows, {len} bytes"));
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
    let vin = r.GetCurrentMediaType(vs).map_err(hr("video type"))?;
    let pcms = audio
        .iter()
        .map(|&s| {
            let _ = r.SetStreamSelection(s, true);
            pcm_type(&r, s)
        })
        .collect();
    Ok(Source { r, vs, vin, pcms })
}

/// Va à `secs` (instant Media Foundation) : chaque flux repart de là, la vidéo de l'image clé d'avant.
unsafe fn seek_to(r: &IMFSourceReader, secs: f64) {
    let pos = windows::Win32::System::Com::StructuredStorage::PROPVARIANT::from((secs.max(0.0) * 1e7) as i64);
    let _ = r.SetCurrentPosition(&GUID::zeroed(), &pos);
}

/// Le débit de l'encodeur vidéo : moyen (`bitrate`) avec des pointes jusqu'à 1,5 fois plus (débit variable
/// limité ; sinon débit constant), et une image clé toutes les `gop` images. Sans réglage explicite,
/// certains encodeurs de carte graphique visent une qualité et donnent un fichier deux fois plus lourd.
/// Ce que l'encodeur a vraiment pris est noté dans le journal.
/// Réglages de l'encodeur vidéo : débit moyen, plafond (`peak` : celui de l'original sur une
/// seconde, ramené au nouveau format), mémoire tampon pleine au départ et qualité minimale. Sans ces
/// deux derniers, un encodeur de carte graphique donnait à la toute première image, sur une vidéo au
/// débit moyen faible (bureau immobile), une poignée d'octets : une image très floue, nette quelques
/// images plus loin.
unsafe fn rate_control(w: &IMFSinkWriter, stream: u32, bitrate: u32, peak: u32, gop: u32, codec: Codec) {
    use windows::core::Interface;
    use windows::Win32::System::Variant::VARIANT;
    let mut api: *mut core::ffi::c_void = std::ptr::null_mut();
    if w.GetServiceForStream(stream, &GUID::zeroed(), &ICodecAPI::IID, &mut api).is_err() || api.is_null() {
        log("video export: no encoder settings (rate control left to the encoder)");
        return;
    }
    let api = ICodecAPI::from_raw(api);
    let set = |key: &GUID, v: u32| api.SetValue(key, &VARIANT::from(v)).is_ok();
    let max = peak.max(bitrate.saturating_mul(3) / 2).min(150_000_000);
    let vbr = set(&CODECAPI_AVEncCommonRateControlMode, eAVEncCommonRateControlMode_PeakConstrainedVBR.0 as u32);
    if vbr {
        set(&CODECAPI_AVEncCommonMaxBitRate, max);
    } else {
        set(&CODECAPI_AVEncCommonRateControlMode, eAVEncCommonRateControlMode_CBR.0 as u32);
    }
    set(&CODECAPI_AVEncCommonMeanBitRate, bitrate);
    set(&CODECAPI_AVEncMPVGOPSize, gop);
    // mémoire tampon : deux secondes au débit le plus haut, pleine dès le départ (la première image, une
    // image clé, peut en prendre une bonne part)
    let buffer = max.saturating_mul(2);
    let buf_ok = set(&CODECAPI_AVEncCommonBufferSize, buffer);
    let level_ok = set(&CODECAPI_AVEncCommonBufferInLevel, buffer);
    // qualité minimale : un plafond de quantification (0 à 51 en H.264 et HEVC, 0 à 255 en AV1)
    let qp = if codec == Codec::Av1 { 160 } else { 38 };
    let qp_ok = set(&CODECAPI_AVEncVideoMaxQP, qp);
    let get = |key: &GUID| api.GetValue(key).ok().and_then(|v| u32::try_from(&v).ok());
    log(&format!(
        "video export: encoder rate control {:?}, mean {:?} kb/s, max {:?} kb/s, key frame every {:?} frames, buffer {} ({}), max QP {qp} ({})",
        get(&CODECAPI_AVEncCommonRateControlMode),
        get(&CODECAPI_AVEncCommonMeanBitRate).map(|b| b / 1000),
        get(&CODECAPI_AVEncCommonMaxBitRate).map(|b| b / 1000),
        get(&CODECAPI_AVEncMPVGOPSize),
        buffer / 1000,
        if buf_ok && level_ok { "ok" } else if buf_ok { "size only" } else { "refused" },
        if qp_ok { "ok" } else { "refused" }
    ));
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
}

/// Décode et réencode en `codec` à `bitrate`. Écrit le fichier principal (`tmp(0)` : la vidéo et le
/// mélange) et une piste audio de plus par fichier (`tmp(1)`…), notés dans `temps`. `started` : les
/// encodeurs ont démarré (une erreur avant, c'est qu'ils refusent ce format). Renvoie le nombre de
/// pistes audio.
#[allow(clippy::too_many_arguments)]
unsafe fn encode(p: &Plan, codec: Codec, bitrate: u32, hw: bool, tmp: &dyn Fn(usize) -> PathBuf, temps: &mut Vec<PathBuf>, started: &mut bool, progress: &AtomicU32, cancel: &AtomicBool) -> Result<usize, String> {
    crate::vdec::init();
    let order = crate::vdec::audio_order(&p.src);
    let Source { mut r, vs, vin, pcms } = open_source(&p.src, &order)?;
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
    let (fw, fh) = (fw as usize, fh as usize);
    let size = ((fw as u64) << 32) | fh as u64;
    // longueur d'une ligne dans les images décodées (si le décodeur la donne)
    let stride_hint = vin.GetUINT32(&MF_MT_DEFAULT_STRIDE).map(|v| (v as i32).unsigned_abs() as usize).unwrap_or(dw as usize);
    // ce que l'encodeur reçoit : des images NV12 rangées sans marge (recopiées une à une, `nv12_sample`)
    let enc_in = (|| -> windows::core::Result<IMFMediaType> {
        let mt = MFCreateMediaType()?;
        mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        mt.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
        mt.SetUINT64(&MF_MT_FRAME_SIZE, size)?;
        mt.SetUINT64(&MF_MT_FRAME_RATE, ((rate.0 as u64) << 32) | rate.1 as u64)?;
        mt.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1u64 << 32) | 1)?;
        mt.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        mt.SetUINT32(&MF_MT_DEFAULT_STRIDE, fw as u32)?;
        mt.SetUINT32(&MF_MT_FIXED_SIZE_SAMPLES, 1)?;
        mt.SetUINT32(&MF_MT_SAMPLE_SIZE, (fw * fh * 3 / 2) as u32)?;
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
        vout.SetUINT64(&MF_MT_FRAME_RATE, ((rate.0 as u64) << 32) | rate.1 as u64)?;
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
        let _ = pa.SetUINT32(&CODECAPI_AVEncMPVGOPSize, ((rate.0 as f64 / rate.1 as f64) * 2.0).round().max(1.0) as u32);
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
    rate_control(&w, vi, bitrate, peak, ((rate.0 as f64 / rate.1 as f64) * 2.0).round().max(1.0) as u32, codec);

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
        tracks.push(Track { stream: s, rate, ch, w: aw, out, at: f64::MIN, done: false });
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
                    let t = ((out * 1e4).round() as i64).max(last_v + 1).max(0);
                    let d = s.GetSampleDuration().ok().filter(|&d| d > 0).unwrap_or(frame_dur);
                    let n = nv12_sample(&s, fw, fh, stride_hint, last_v < 0)?;
                    n.SetSampleTime(t).map_err(hr("video sample"))?;
                    n.SetSampleDuration(d).map_err(hr("video sample"))?;
                    if last_v < 0 {
                        n.SetUINT32(&MFSampleExtension_CleanPoint, 1).map_err(hr("video sample"))?;
                        let key = s.GetUINT32(&MFSampleExtension_CleanPoint).unwrap_or(0);
                        log(&format!("video export: first frame written: source {ms:.1} ms (frame at {f} ms), decoded as key frame: {key}"));
                    }
                    last_v = t;
                    w.WriteSample(vi, &n).map_err(hr("encode video"))?;
                    // l'encodeur a pris la première image : il a bien démarré (une erreur avant, et on
                    // essaie autrement)
                    *started = true;
                    keep_up(&w, vi, &mut patient);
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
    progress.store(1000, Ordering::Release);
    drop(r);
    w.Finalize().map_err(hr("finalize"))?;
    for t in tracks.iter().skip(1) {
        t.w.Finalize().map_err(hr("finalize audio"))?;
    }
    Ok(tracks.len())
}

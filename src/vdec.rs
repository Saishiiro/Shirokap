//! Lecture des vidéos avec les décodeurs de Windows (Media Foundation) : durée, vignette, et un
//! lecteur qui décode dans un fil à part pour la visionneuse de la galerie et l'éditeur vidéo. Rien à télécharger :
//! H.264 se lit sur tous les Windows ; HEVC et AV1 si leur extension Windows est installée.

use eframe::egui::{self, Color32, ColorImage};
use std::{
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};
use windows::{
    core::HSTRING,
    Win32::{
        Media::MediaFoundation::*,
        System::Com::{CoInitializeEx, StructuredStorage::PROPVARIANT, COINIT_MULTITHREADED},
    },
};

/// Les vidéos ne sont jamais décodées plus grandes que ça (la visionneuse reste fluide).
pub const MAX: (u32, u32) = (1920, 1080);

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

/// Media Foundation démarré pour ce processus, COM prêt pour ce fil. Toujours dans un fil à nous
/// (jamais celui d'une fenêtre, qui a son propre mode COM).
pub(crate) fn init() {
    use std::sync::Once;
    static START: Once = Once::new();
    unsafe {
        // déjà initialisé autrement sur ce fil (fenêtre) : sans importance, l'erreur est ignorée
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    START.call_once(|| unsafe {
        let _ = MFStartup(MF_VERSION, MFSTARTUP_LITE);
    });
}

/// De combien tourner les images pour les voir droites : 90, 180 ou 270 degrés dans le sens des aiguilles
/// d'une montre, 0 en général. Un téléphone tenu debout filme couché, et le note dans le fichier.
pub(crate) unsafe fn turn_of(r: &IMFSourceReader, stream: u32) -> u32 {
    r.GetNativeMediaType(stream, 0).ok().and_then(|t| t.GetUINT32(&MF_MT_VIDEO_ROTATION).ok()).filter(|d| matches!(d, 90 | 180 | 270)).unwrap_or(0)
}

/// Ces images-là, c'est nous qui les tournons : Windows, lui, les ferait tenir dans un cadre couché, toutes
/// petites entre deux bandes noires.
pub(crate) unsafe fn keep_flat(r: &IMFSourceReader, stream: u32) {
    use windows::core::Interface;
    let Ok(ex) = r.cast::<IMFSourceReaderEx>() else { return };
    for i in 0..8 {
        let mut t = None;
        if ex.GetTransformForStream(stream, i, None, &mut t).is_err() {
            break;
        }
        if let Some(c) = t.and_then(|t| t.cast::<IMFVideoProcessorControl>().ok()) {
            let _ = c.SetRotation(ROTATION_NONE);
        }
    }
}

/// Une image de `w` × `h` tournée de `turn` degrés dans le sens des aiguilles d'une montre. Par petits
/// carrés : lire une grande image en colonnes, d'un bout à l'autre, est lent.
pub(crate) fn turned<T: Copy>(px: &[T], w: usize, h: usize, turn: u32) -> Vec<T> {
    let mut out = px.to_vec();
    if turn == 180 {
        out.reverse();
        return out;
    }
    const B: usize = 32;
    for by in (0..h).step_by(B) {
        for bx in (0..w).step_by(B) {
            for y in by..(by + B).min(h) {
                for x in bx..(bx + B).min(w) {
                    // la première ligne devient la dernière colonne (90), ou la première (270)
                    let to = if turn == 90 { x * h + (h - 1 - y) } else { (w - 1 - x) * h + y };
                    out[to] = px[y * w + x];
                }
            }
        }
    }
    out
}

/// Un fichier ouvert, décodé en images RGB32 (redimensionnées si besoin), droites.
pub(crate) struct Reader {
    r: IMFSourceReader,
    /// taille des images en sortie
    pub(crate) w: u32,
    pub(crate) h: u32,
    /// la même avant de les tourner, et de combien
    flat: (u32, u32),
    pub(crate) turn: u32,
    stride: i32,
    pub(crate) duration: f64,
    /// taille de la vidéo (telle qu'on la voit), et ses images par seconde (0 si le fichier ne le dit pas)
    pub(crate) native: (u32, u32),
    pub(crate) fps: f64,
}

/// Une image décodée : son instant (secondes) et ses pixels.
pub struct Frame {
    pub pts: f64,
    pub img: ColorImage,
}

pub(crate) enum Read {
    Frame(Frame),
    End,
}

/// Ce que donne le décodage pendant la lecture (`Reader::read_live`).
enum Live {
    Frame(Frame),
    End,
    /// rien à montrer pour l'instant : des images déjà dépassées ont été passées (de quoi laisser
    /// passer un déplacement demandé entre-temps)
    Behind,
}

/// Retard d'une image sur l'horloge (secondes) à partir duquel la lecture rattrape : en dessous, l'écart
/// avec le son ne se remarque pas.
const LATE: f64 = 0.08;

/// Le rythme des images pendant la lecture : la dernière partie, et le rattrapage quand le décodage ne
/// suit plus.
struct Pace {
    sent: Instant,
    pts: f64,
    /// en train de rattraper un retard
    behind: bool,
    jumped: Option<Instant>,
    /// pour le journal : images montrées, sautées en rattrapant, sauts
    shown: u32,
    late: u32,
    jumps: u32,
    what: String,
}

impl Drop for Pace {
    fn drop(&mut self) {
        if self.late > 0 || self.jumps > 0 {
            crate::common::log(&format!("player: {}: {} images shown, {} skipped to catch up, {} jump(s)", self.what, self.shown, self.late, self.jumps));
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Pick {
    Show,
    Skip,
    Jump,
}

impl Pace {
    fn new() -> Pace {
        Pace { sent: Instant::now(), pts: f64::MIN, behind: false, jumped: None, shown: 0, late: 0, jumps: 0, what: String::new() }
    }

    /// Un déplacement : la première image qui suit part toujours.
    fn restart(&mut self) {
        (self.pts, self.behind) = (f64::MIN, false);
    }

    /// Que faire de l'image `pts` (longue de `dur`), l'horloge étant à `now`, à la vitesse `rate` ?
    fn judge(&mut self, pts: f64, dur: f64, now: f64, rate: f64) -> Pick {
        // en secondes de montre
        let late = (now - (pts + dur)) / rate.max(0.01);
        if late > LATE {
            self.behind = true;
        } else if late < -0.02 {
            self.behind = false;
        }
        if self.behind {
            if late * rate > 1.0 && self.jumped.is_none_or(|t| t.elapsed() > Duration::from_millis(500)) {
                self.jumped = Some(Instant::now());
                self.jumps += 1;
                return Pick::Jump;
            }
            // une sur deux, le temps de rattraper ; si le retard grandit quand même, une toutes les 30 ms ;
            // très en retard, aucune (elle se verrait à côté du son)
            let skip = if late > 0.15 { late > 0.3 || self.sent.elapsed() < Duration::from_millis(30) } else { pts - self.pts < (1.9 * dur).max(0.0065 * rate) };
            if skip {
                self.late += 1;
                return Pick::Skip;
            }
            return Pick::Show;
        }
        // plus serrées que 6,5 ms à l'écran (jusqu'à 144 par seconde, toutes sont montrées)
        if pts - self.pts < 0.0065 * rate - 1e-6 {
            return Pick::Skip;
        }
        Pick::Show
    }
}

/// Horloge de lecture du lecteur, partagée avec son fil de décodage.
#[derive(Clone, Copy)]
struct Clock {
    base: f64,
    since: Option<Instant>,
    rate: f64,
}

impl Clock {
    /// Position de lecture (secondes), et la vitesse ; None en pause.
    fn now(&self) -> Option<(f64, f64)> {
        self.since.map(|t| (self.base + t.elapsed().as_secs_f64() * self.rate, self.rate))
    }
}

impl Reader {
    pub(crate) fn open(path: &Path, max: (u32, u32)) -> Option<Reader> {
        init();
        unsafe {
            let mut attrs = None;
            MFCreateAttributes(&mut attrs, 1).ok()?;
            let attrs = attrs?;
            // conversion en RGB et redimensionnement par Media Foundation
            attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1).ok()?;
            let r = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), &attrs).ok()?;
            let _ = r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false);
            r.SetStreamSelection(VIDEO, true).ok()?;
            let native = r.GetNativeMediaType(VIDEO, 0).ok()?;
            let fs = native.GetUINT64(&MF_MT_FRAME_SIZE).ok()?;
            let (nw, nh) = ((fs >> 32) as u32, (fs & 0xffff_ffff) as u32);
            let fps = native
                .GetUINT64(&MF_MT_FRAME_RATE)
                .ok()
                .map(|v| ((v >> 32) as f64, (v & 0xffff_ffff) as f64))
                .filter(|&(n, d)| n > 0.0 && d > 0.0)
                .map(|(n, d)| n / d)
                .unwrap_or(0.0);
            let mt = MFCreateMediaType().ok()?;
            mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).ok()?;
            mt.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).ok()?;
            let turn = turn_of(&r, VIDEO);
            let seen = if turn % 180 == 90 { (nh, nw) } else { (nw, nh) };
            let k = (max.0 as f64 / seen.0.max(1) as f64).min(max.1 as f64 / seen.1.max(1) as f64).min(1.0);
            let (w, h) = (((nw as f64 * k) as u32).max(2) & !1, ((nh as f64 * k) as u32).max(2) & !1);
            if (w, h) != (nw, nh) {
                let _ = mt.SetUINT64(&MF_MT_FRAME_SIZE, ((w as u64) << 32) | h as u64);
            }
            if r.SetCurrentMediaType(VIDEO, None, &mt).is_err() {
                // redimensionnement refusé : taille d'origine
                let _ = mt.DeleteItem(&MF_MT_FRAME_SIZE);
                r.SetCurrentMediaType(VIDEO, None, &mt).ok()?;
            }
            if turn != 0 {
                keep_flat(&r, VIDEO);
            }
            let duration = r
                .GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
                .ok()
                .and_then(|v| u64::try_from(&v).ok())
                .map(|d| d as f64 / 1e7)
                .unwrap_or(0.0);
            let mut rd = Reader { r, w: 0, h: 0, flat: (0, 0), turn, stride: 0, duration, native: seen, fps };
            rd.read_format()?;
            Some(rd)
        }
    }

    /// Taille et pas des lignes des images en sortie (relus si le format change en route).
    fn read_format(&mut self) -> Option<()> {
        unsafe {
            let cur = self.r.GetCurrentMediaType(VIDEO).ok()?;
            let fs = cur.GetUINT64(&MF_MT_FRAME_SIZE).ok()?;
            let (w, h) = ((fs >> 32) as u32, (fs & 0xffff_ffff) as u32);
            self.flat = (w, h);
            (self.w, self.h) = if self.turn % 180 == 90 { (h, w) } else { (w, h) };
            self.stride = cur.GetUINT32(&MF_MT_DEFAULT_STRIDE).map(|s| s as i32).unwrap_or(w as i32 * 4);
        }
        Some(())
    }

    pub(crate) fn seek(&self, secs: f64) {
        let pos = PROPVARIANT::from((secs.max(0.0) * 1e7) as i64);
        unsafe {
            let _ = self.r.SetCurrentPosition(&windows::core::GUID::zeroed(), &pos);
        }
    }

    pub(crate) fn read(&mut self) -> Option<Read> {
        self.read_from(f64::MIN)
    }

    /// Image suivante, en passant sans les recopier celles d'avant `from` (secondes) : après un grand
    /// déplacement, le décodage repart de l'image clé d'avant, parfois des centaines d'images plus tôt.
    pub(crate) fn read_from(&mut self, from: f64) -> Option<Read> {
        loop {
            let (mut flags, mut ts, mut sample) = (0u32, 0i64, None);
            unsafe { self.r.ReadSample(VIDEO, 0, None, Some(&mut flags), Some(&mut ts), Some(&mut sample)).ok()? };
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                return Some(Read::End);
            }
            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                self.read_format()?;
            }
            let Some(sample) = sample else { continue }; // trou dans le flux
            let pts = ts as f64 / 1e7;
            if pts < from {
                continue;
            }
            return self.convert(&sample, pts).map(Read::Frame);
        }
    }

    /// Image suivante pour la lecture, comme `read_from`, mais seulement celles qui servent :
    /// - plus rapprochées que ce qu'un écran montre (120 images par seconde lues à ×2 : 240), une sur deux
    ///   suffit, à intervalle régulier : le décodage suit, et le mouvement reste égal ;
    /// - un peu en retard, une image part quand même (elle se voit aussitôt) : la sauter pour quelques
    ///   millisecondes faisait un à-coup, plusieurs fois par vidéo. Au-delà de `LATE`, on rattrape : une
    ///   sur deux seulement est recopiée (moins encore si le retard grandit), jusqu'à avoir de nouveau de
    ///   l'avance ;
    /// - plus d'une seconde de retard fait sauter plus loin d'un coup (vers l'image clé d'avant
    ///   l'horloge, un peu en avance) ; `last` est alors oublié (le prochain déplacement repart de l'image
    ///   clé).
    fn read_live(&mut self, from: f64, clock: &Mutex<Clock>, pace: &mut Pace, last: &mut Option<f64>) -> Option<Live> {
        let dur = 1.0 / if self.fps > 0.0 { self.fps } else { 30.0 };
        for _ in 0..30 {
            let (mut flags, mut ts, mut sample) = (0u32, 0i64, None);
            unsafe { self.r.ReadSample(VIDEO, 0, None, Some(&mut flags), Some(&mut ts), Some(&mut sample)).ok()? };
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                return Some(Live::End);
            }
            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                self.read_format()?;
            }
            let Some(sample) = sample else { continue }; // trou dans le flux
            let pts = ts as f64 / 1e7;
            // avant l'instant demandé, ou (après un saut vers l'image clé d'avant) déjà montrée
            if pts < from || pts <= pace.pts {
                continue;
            }
            if let Some((now, rate)) = clock.lock().ok().and_then(|c| c.now()) {
                match pace.judge(pts, dur, now, rate) {
                    Pick::Show => {}
                    Pick::Skip => continue,
                    Pick::Jump => {
                        self.seek((now + 0.5 * rate).min(self.duration - 0.05));
                        *last = None;
                        continue;
                    }
                }
            }
            pace.sent = Instant::now();
            pace.pts = pts;
            pace.shown += 1;
            return self.convert(&sample, pts).map(Live::Frame);
        }
        Some(Live::Behind)
    }

    /// Pixels BGRA de Media Foundation → image egui (opaque).
    fn convert(&self, sample: &IMFSample, pts: f64) -> Option<Frame> {
        unsafe {
            let buf = sample.ConvertToContiguousBuffer().ok()?;
            let (w, h) = (self.flat.0 as usize, self.flat.1 as usize);
            let mut px = vec![Color32::BLACK; w * h];
            // tampon 2D : son vrai pas de ligne (une image peut être rangée de bas en haut)
            let mut copied = false;
            if let Ok(b2) = windows::core::Interface::cast::<IMF2DBuffer>(&buf) {
                let (mut p, mut pitch) = (std::ptr::null_mut(), 0i32);
                if b2.Lock2D(&mut p, &mut pitch).is_ok() {
                    copy_rows(p, pitch, w, h, &mut px);
                    let _ = b2.Unlock2D();
                    copied = true;
                }
            }
            if !copied {
                let (mut p, mut len) = (std::ptr::null_mut(), 0u32);
                buf.Lock(&mut p, None, Some(&mut len)).ok()?;
                let pitch = if self.stride != 0 { self.stride } else { w as i32 * 4 };
                let need = pitch.unsigned_abs() as usize * h;
                if (len as usize) >= need {
                    // pas négatif : la première ligne est la dernière du tampon
                    let start = if pitch < 0 { p.add(need - pitch.unsigned_abs() as usize) } else { p };
                    copy_rows(start, pitch, w, h, &mut px);
                }
                let _ = buf.Unlock();
            }
            if self.turn != 0 {
                px = turned(&px, w, h, self.turn);
            }
            Some(Frame { pts, img: ColorImage { size: [self.w as usize, self.h as usize], pixels: px } })
        }
    }
}

unsafe fn copy_rows(p: *const u8, pitch: i32, w: usize, h: usize, out: &mut [Color32]) {
    for y in 0..h {
        let row = std::slice::from_raw_parts(p.offset(y as isize * pitch as isize), w * 4);
        let dst = &mut out[y * w..(y + 1) * w];
        // quatre pixels à la fois (une image de 1080p à 120 par seconde : 250 millions de pixels par
        // seconde) ; les derniers de la ligne un par un
        let n = copy_row_sse2(row, dst);
        for (d, s) in dst[n..].iter_mut().zip(row[n * 4..].chunks_exact(4)) {
            *d = Color32::from_rgb(s[2], s[1], s[0]);
        }
    }
}

/// BGRA → RGBA opaque, par quatre pixels (SSE2 : tout processeur 64 bits). Renvoie combien sont faits.
#[cfg(target_arch = "x86_64")]
unsafe fn copy_row_sse2(row: &[u8], dst: &mut [Color32]) -> usize {
    use std::arch::x86_64::{__m128i, _mm_and_si128, _mm_loadu_si128, _mm_or_si128, _mm_set1_epi32, _mm_slli_epi32, _mm_srli_epi32, _mm_storeu_si128};
    let n = (row.len() / 4).min(dst.len()) / 4 * 4;
    let (green, low, alpha) = (_mm_set1_epi32(0x0000_ff00), _mm_set1_epi32(0x0000_00ff), _mm_set1_epi32(0xff00_0000_u32 as i32));
    for i in (0..n).step_by(4) {
        let v = _mm_loadu_si128(row.as_ptr().add(i * 4) as *const __m128i);
        let r = _mm_and_si128(_mm_srli_epi32::<16>(v), low);
        let b = _mm_slli_epi32::<16>(_mm_and_si128(v, low));
        let o = _mm_or_si128(_mm_or_si128(r, b), _mm_or_si128(_mm_and_si128(v, green), alpha));
        _mm_storeu_si128(dst.as_mut_ptr().add(i) as *mut __m128i, o);
    }
    n
}

#[cfg(not(target_arch = "x86_64"))]
unsafe fn copy_row_sse2(_: &[u8], _: &mut [Color32]) -> usize {
    0
}

/// Une image de la vidéo vers `secs` (pour une vignette), au plus `max` pixels. Dans un fil à nous.
fn frame_at(path: &Path, secs: f64, max: (u32, u32)) -> Option<(image::RgbaImage, f64)> {
    let mut r = Reader::open(path, max)?;
    let at = secs.min((r.duration - 0.1).max(0.0));
    if at > 0.0 {
        r.seek(at);
    }
    let mut last = None;
    // depuis l'image clé d'avant : on avance jusqu'au bon instant (quelques images au plus)
    for _ in 0..240 {
        match r.read()? {
            Read::Frame(f) => {
                let done = f.pts + 0.02 >= at;
                last = Some(f);
                if done {
                    break;
                }
            }
            Read::End => break,
        }
    }
    let f = last?;
    let [w, h] = f.img.size;
    let raw: Vec<u8> = f.img.pixels.iter().flat_map(|c| [c.r(), c.g(), c.b(), 255]).collect();
    Some((image::RgbaImage::from_raw(w as u32, h as u32, raw)?, r.duration))
}

/// Fichier où la durée d'une vidéo est notée, à côté de sa vignette.
pub fn meta_path(video: &Path) -> PathBuf {
    crate::common::thumb_path(video).with_extension("dur")
}

/// Crée la vignette d'une vidéo (une image prise vers 1 s) et note sa durée. Le décodage se fait
/// dans un fil à part (Media Foundation y a son propre mode COM).
pub fn make_thumb(video: &Path) -> bool {
    let video = video.to_path_buf();
    std::thread::spawn(move || {
        crate::common::thread_role("video thumbnail");
        let Some((img, dur)) = frame_at(&video, 1.0, (960, 540)) else { return false };
        crate::common::make_thumb(&img, &crate::common::thumb_path(&video));
        let _ = std::fs::write(meta_path(&video), format!("{dur:.3}"));
        true
    })
    .join()
    .unwrap_or(false)
}

/// Durée notée avec la vignette (secondes).
pub fn duration(video: &Path) -> Option<f64> {
    std::fs::read_to_string(meta_path(video)).ok()?.trim().parse().ok()
}

// ---------- lecteur ----------
enum Cmd {
    /// aller à cet instant ; le numéro distingue les demandes (les images d'avant sont ignorées) ; la
    /// première image montrée est la première qui commence à partir du dernier nombre (secondes)
    Seek(f64, u64, f64),
}

/// Va à l'instant `t` pour montrer la première image à partir de `from`. Un peu plus loin dans la même
/// lancée (moins d'une seconde après la dernière image lue, `last`), le décodage continue simplement :
/// pas de retour à l'image clé d'avant. Sinon `last` est oublié.
fn go_to(r: &Reader, t: f64, from: f64, last: &mut Option<f64>, ended: bool) {
    if ended || !last.is_some_and(|l| from > l && t - l < 1.0) {
        r.seek(t);
        *last = None;
    }
}

enum Msg {
    Frame(u64, Frame),
    End(u64),
}

/// Lecteur de la visionneuse : un fil décode quelques images d'avance, l'interface montre celle qui
/// correspond à l'horloge de lecture.
pub struct Player {
    cmd: mpsc::Sender<Cmd>,
    rx: mpsc::Receiver<Msg>,
    gen: u64,
    pub duration: f64,
    /// position (secondes) quand la lecture est en pause, ou au moment où elle a repris
    base: f64,
    since: Option<Instant>,
    /// image décodée pas encore due
    pending: Option<Frame>,
    /// on attend la première image après un déplacement (montrée même en pause)
    waiting: bool,
    ended: bool,
    /// une image a déjà été montrée
    pub shown: bool,
    /// pistes audio du fichier : la 1 (le mélange) jouée seule au départ ; avec les pistes séparées, on
    /// peut écouter à la place le son du PC, le micro, ou les deux
    tracks: Vec<Track>,
    /// volume général (0 à 1), appliqué à chaque piste par-dessus le sien
    volume: f32,
    /// vitesse de lecture (1 = normale) ; le son garde sa hauteur
    rate: f64,
    path: std::path::PathBuf,
    /// l'horloge (base, since, rate), recopiée pour le fil de décodage
    clock: Arc<Mutex<Clock>>,
    /// durée d'une image (secondes), et le début de celle qu'on voit
    frame: f64,
    at: Option<f64>,
    /// l'éditeur : garder les pixels de l'image montrée (`pic`), pour y flouter une zone
    pub keep_pic: bool,
    pub pic: Option<Arc<ColorImage>>,
    /// en lecture, mais l'horloge attend la première image après un déplacement (depuis cet instant) :
    /// elle partait tout de suite, et le temps de décoder depuis l'image clé d'avant, la lecture prenait
    /// de l'avance qu'il fallait ensuite rattraper (un gel d'autant plus long que la vitesse est grande)
    starting: Option<Instant>,
}

/// Une piste audio du lecteur : jouée ou non, son volume, et le fil qui la joue quand elle l'est.
struct Track {
    /// son numéro de flux chez Media Foundation
    stream: u32,
    /// coupée à l'export : elle ne contient que du silence
    muted: bool,
    on: bool,
    volume: f32,
    sound: Option<Sound>,
}

impl Player {
    /// `volume` : 0 (muet) à 1 (tel quel), réglable ensuite avec `set_volume`.
    pub fn open(path: &Path, volume: f32) -> Option<Player> {
        let (cmd, cmd_rx) = mpsc::channel::<Cmd>();
        let (info_tx, info_rx) = mpsc::channel::<Option<(f64, f64, Vec<(u32, bool)>, mpsc::Receiver<Msg>)>>();
        let path = path.to_path_buf();
        let path_decode = path.clone();
        let clock = Arc::new(Mutex::new(Clock { base: 0.0, since: None, rate: 1.0 }));
        let clock_decode = clock.clone();
        std::thread::spawn(move || {
            crate::common::thread_role("video decode");
            let mut pace = Pace::new();
            let path = path_decode;
            let Some(mut r) = Reader::open(&path, MAX) else {
                let _ = info_tx.send(None);
                return;
            };
            // images décodées d'avance : trois à 60 par seconde, six à 120 (50 ms, de quoi absorber un à-coup)
            let (tx, rx) = mpsc::sync_channel::<Msg>(((r.fps / 20.0).round() as usize).clamp(3, 6));
            pace.what = format!("{} x {}, {:.0} fps", r.w, r.h, r.fps);
            if r.turn != 0 {
                crate::common::log(&format!("player: {} x {} in the file, turned by {} degrees", r.flat.0, r.flat.1, r.turn));
            }
            // les pistes, et celles que Shirokap a coupées à l'export
            let order = unsafe { audio_order(&path) };
            let muted = Some(crate::mp4audio::muted(&path)).filter(|m| m.len() == order.len()).unwrap_or_else(|| vec![false; order.len()]);
            let _ = info_tx.send(Some((r.duration, if r.fps > 0.0 { 1.0 / r.fps } else { 0.02 }, order.into_iter().zip(muted).collect(), rx)));
            let mut gen = 0u64;
            let mut skip_to = f64::MIN;
            let mut ended = false;
            let mut last: Option<f64> = None;
            'run: loop {
                // dernière demande de déplacement (les précédentes sont dépassées)
                let mut seek = None;
                let next = if ended { cmd_rx.recv().ok() } else { cmd_rx.try_recv().ok() };
                if ended && next.is_none() {
                    return; // lecteur fermé
                }
                if let Some(Cmd::Seek(t, g, from)) = next {
                    seek = Some((t, g, from));
                }
                while let Ok(Cmd::Seek(t, g, from)) = cmd_rx.try_recv() {
                    seek = Some((t, g, from));
                }
                if let Some((t, g, from)) = seek {
                    gen = g;
                    skip_to = from;
                    pace.restart();
                    go_to(&r, t, from, &mut last, ended);
                    ended = false;
                }
                // depuis l'image clé d'avant : on saute jusqu'à l'instant demandé (et celles que l'horloge a
                // déjà dépassées)
                match r.read_live(skip_to, &clock_decode, &mut pace, &mut last) {
                    Some(Live::Behind) => {}
                    Some(Live::Frame(f)) => {
                        last = Some(f.pts);
                        let mut msg = Msg::Frame(gen, f);
                        loop {
                            match tx.try_send(msg) {
                                Ok(()) => break,
                                Err(mpsc::TrySendError::Full(m)) => {
                                    msg = m;
                                    // file pleine : on attend, mais un déplacement passe avant
                                    match cmd_rx.recv_timeout(Duration::from_millis(5)) {
                                        Ok(Cmd::Seek(t, g, from)) => {
                                            gen = g;
                                            skip_to = from;
                                            pace.restart();
                                            go_to(&r, t, from, &mut last, false);
                                            continue 'run;
                                        }
                                        Err(mpsc::RecvTimeoutError::Disconnected) => return,
                                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                                    }
                                }
                                Err(mpsc::TrySendError::Disconnected(_)) => return,
                            }
                        }
                    }
                    Some(Live::End) | None => {
                        ended = true;
                        if tx.send(Msg::End(gen)).is_err() {
                            return;
                        }
                    }
                }
            }
        });
        let (duration, frame, order, rx) = info_rx.recv_timeout(Duration::from_secs(5)).ok().flatten()?;
        let n = order.len();
        let tracks = order.into_iter().map(|(stream, muted)| Track { stream, muted, on: false, volume: 1.0, sound: None }).collect();
        let mut p = Player { cmd, rx, gen: 0, duration, base: 0.0, since: None, pending: None, waiting: true, ended: false, shown: false, tracks, volume, rate: 1.0, path: path.clone(), clock, frame, at: None, keep_pic: false, pic: None, starting: None };
        if n > 0 {
            p.set_track(0, true);
        }
        Some(p)
    }

    pub fn playing(&self) -> bool {
        self.since.is_some() || self.starting.is_some()
    }

    /// L'horloge part (la première image après un déplacement est là), et le son avec.
    fn start_clock(&mut self) {
        self.starting = None;
        self.since = Some(Instant::now());
        self.share_clock();
        self.to_sound(|| ACmd::Play(self.base, Instant::now()));
    }

    /// Recopie l'horloge pour le fil de décodage (après chaque changement de `base`, `since` ou `rate`).
    fn share_clock(&self) {
        if let Ok(mut c) = self.clock.lock() {
            *c = Clock { base: self.base, since: self.since, rate: self.rate };
        }
    }

    /// Position de lecture (secondes).
    pub fn pos(&self) -> f64 {
        let p = self.base + self.since.map(|t| t.elapsed().as_secs_f64() * self.rate).unwrap_or(0.0);
        if self.duration > 0.0 {
            p.min(self.duration)
        } else {
            p
        }
    }

    pub fn play(&mut self) {
        if self.playing() {
            return;
        }
        if self.ended && self.pos() >= self.duration - 0.05 {
            self.seek(0.0); // fini : on recommence
        }
        if self.waiting {
            self.starting = Some(Instant::now()); // l'image arrive : l'horloge partira avec elle
        } else {
            self.start_clock();
        }
    }

    /// Envoie la même demande à chaque piste jouée.
    fn to_sound(&self, c: impl Fn() -> ACmd) {
        for t in &self.tracks {
            if let Some(s) = &t.sound {
                s.send(c());
            }
        }
    }

    /// Nombre de pistes audio du fichier.
    pub fn audio_tracks(&self) -> usize {
        self.tracks.len()
    }

    /// Piste `k` : jouée ou non, et son volume (0 à 1).
    pub fn track(&self, k: usize) -> (bool, f32) {
        self.tracks.get(k).map(|t| (t.on, t.volume)).unwrap_or((false, 0.0))
    }

    /// La piste `k` a été coupée à l'export (plus aucun son dedans).
    pub fn track_muted(&self, k: usize) -> bool {
        self.tracks.get(k).is_some_and(|t| t.muted)
    }

    /// Joue ou coupe la piste `k` (son fil part ou s'arrête ; elle reprend à la position de lecture).
    pub fn set_track(&mut self, k: usize, on: bool) {
        let (volume, playing, pos) = (self.volume, self.since.is_some(), self.pos());
        let Some(t) = self.tracks.get_mut(k) else { return };
        if on == t.on {
            return;
        }
        t.on = on;
        if on {
            let s = Sound::open(&self.path, t.stream, volume * t.volume, self.rate);
            if playing {
                s.send(ACmd::Play(pos, Instant::now()));
            }
            t.sound = Some(s);
        } else {
            t.sound = None; // le fil s'arrête
        }
    }

    /// Volume de la piste `k` (0 à 1 ; jusqu'à 2 pour entendre un son monté dans l'éditeur).
    pub fn set_track_volume(&mut self, k: usize, v: f32) {
        let volume = self.volume;
        if let Some(t) = self.tracks.get_mut(k) {
            t.volume = v.clamp(0.0, crate::montage::VOL_MAX);
            if let Some(s) = &t.sound {
                s.send(ACmd::Volume(volume * t.volume));
            }
        }
    }

    pub fn pause(&mut self) {
        self.base = self.pos();
        self.since = None;
        self.starting = None;
        self.share_clock();
        self.to_sound(|| ACmd::Pause);
    }

    /// Volume du son : 0 (muet) à 1 (tel quel).
    pub fn set_volume(&mut self, v: f32) {
        self.volume = v.clamp(0.0, 1.0);
        for t in &self.tracks {
            if let Some(s) = &t.sound {
                s.send(ACmd::Volume(self.volume * t.volume));
            }
        }
    }

    /// Vitesse de lecture (1 = normale, 2 = deux fois plus vite…) : l'image suit, le son aussi, sans
    /// devenir plus aigu ni plus grave.
    pub fn set_rate(&mut self, rate: f64) {
        let rate = rate.clamp(0.1, 4.0);
        if (rate - self.rate).abs() < 1e-9 {
            return;
        }
        // (l'horloge qui attend sa première image partira à la nouvelle vitesse)
        let playing = self.since.is_some();
        if playing {
            self.base = self.pos();
            self.since = Some(Instant::now());
        }
        self.rate = rate;
        self.share_clock();
        let base = self.base;
        self.to_sound(|| ACmd::Rate(rate));
        if playing {
            self.to_sound(|| ACmd::Play(base, Instant::now()));
        }
    }

    pub fn toggle(&mut self) {
        if self.playing() {
            self.pause()
        } else {
            self.play()
        }
    }

    pub fn seek(&mut self, secs: f64) {
        // l'image affichée à cet instant : elle a commencé avant, de moins que sa durée
        self.seek_from(secs, secs - self.frame + 0.0005);
    }

    /// Début (secondes) de l'image qu'on voit.
    pub fn shown_at(&self) -> Option<f64> {
        self.at
    }

    /// Va à `secs`, et montre la première image qui commence à partir de `from` (l'éditeur vidéo : à
    /// l'image près).
    pub fn seek_from(&mut self, secs: f64, from: f64) {
        let t = secs.clamp(0.0, self.duration.max(0.0));
        self.gen += 1;
        let _ = self.cmd.send(Cmd::Seek(t, self.gen, from));
        self.base = t;
        // en lecture : l'horloge et le son s'arrêtent le temps que la première image arrive
        if self.since.take().is_some() || self.starting.is_some() {
            self.starting = Some(Instant::now());
            self.to_sound(|| ACmd::Pause);
        }
        self.share_clock();
        self.pending = None;
        self.waiting = true;
        self.ended = false;
    }

    /// Met dans `tex` l'image due à la position de lecture. Vrai si l'image a changé.
    pub fn tick(&mut self, ctx: &egui::Context, tex: &mut egui::TextureHandle) -> bool {
        // la première image tarde trop : l'horloge part quand même
        if self.starting.is_some_and(|t| t.elapsed() > Duration::from_secs(2)) {
            self.start_clock();
        }
        let now = self.pos();
        let mut show: Option<Frame> = None;
        // en pause : une seule image après un déplacement, les suivantes attendent la reprise (les montrer
        // faisait bouger l'image juste après le clic)
        while self.playing() || self.waiting {
            let msg = match self.pending.take() {
                Some(f) => Msg::Frame(self.gen, f),
                None => match self.rx.try_recv() {
                    Ok(m) => m,
                    Err(_) => break,
                },
            };
            match msg {
                Msg::Frame(g, _) if g != self.gen => {}
                Msg::Frame(_, f) => {
                    if self.waiting {
                        // première image après un déplacement : montrée tout de suite (en lecture,
                        // l'horloge part avec elle)
                        self.waiting = false;
                        show = Some(f);
                        if self.starting.is_some() {
                            self.start_clock();
                        }
                        if !self.playing() {
                            break;
                        }
                    } else if f.pts <= now + 0.005 {
                        show = Some(f);
                    } else {
                        self.pending = Some(f);
                        break;
                    }
                }
                Msg::End(g) if g == self.gen => {
                    self.ended = true;
                    if self.starting.is_some() {
                        self.start_clock(); // pas d'image après ce déplacement : la fin s'en occupe
                    }
                    break;
                }
                Msg::End(_) => {}
            }
        }
        if self.playing() {
            if self.ended && self.pending.is_none() && now >= self.duration - 0.02 {
                self.base = self.duration;
                self.since = None; // fin de la vidéo : pause sur la dernière image
                self.starting = None;
                self.share_clock();
                self.to_sound(|| ACmd::Pause);
            }
            ctx.request_repaint_after(Duration::from_millis(8));
        } else if self.waiting {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        match show {
            Some(f) => {
                // même taille : l'image est recopiée dans la texture existante (pas une nouvelle texture
                // de 8 Mo réservée à chaque image, 60 fois par seconde, ce qui malmène le pilote graphique)
                self.at = Some(f.pts);
                let img = Arc::new(f.img);
                if self.keep_pic {
                    self.pic = Some(img.clone());
                }
                if tex.size() == img.size {
                    tex.set_partial([0, 0], egui::ImageData::Color(img), egui::TextureOptions::LINEAR);
                } else {
                    tex.set(egui::ImageData::Color(img), egui::TextureOptions::LINEAR);
                }
                self.shown = true;
                true
            }
            None => false,
        }
    }
}

// ---------- son du lecteur ----------
enum ACmd {
    /// jouer à partir de cet instant (demandé à ce moment : le retard pris d'ici là est rattrapé)
    Play(f64, Instant),
    Pause,
    /// volume (0 = muet, 1 = tel quel)
    Volume(f32),
    /// vitesse (prise en compte à la prochaine lecture)
    Rate(f64),
}

/// Son d'une piste audio de la vidéo : un fil la décode et la joue par le système (WASAPI, sortie par
/// défaut). L'image garde la main : à chaque lecture ou déplacement, le son repart du même instant.
/// Plusieurs pistes jouées en même temps : un fil chacune, Windows les mélange.
struct Sound {
    cmd: mpsc::Sender<ACmd>,
}

impl Sound {
    /// Ne bloque pas : le fil ouvre la piste et la sortie, les demandes faites entre-temps attendent.
    fn open(path: &Path, stream: u32, volume: f32, rate: f64) -> Sound {
        let (cmd, rx) = mpsc::channel::<ACmd>();
        let path = path.to_path_buf();
        std::thread::spawn(move || {
            crate::common::thread_role("video sound");
            if let Some(mut out) = AudioOut::open(&path, stream, volume, rate) {
                out.run(rx);
            }
        });
        Sound { cmd }
    }

    fn send(&self, c: ACmd) {
        let _ = self.cmd.send(c);
    }
}

/// Identifiant de chaque flux, par numéro de flux du lecteur (dans un MP4 : le numéro de la piste).
unsafe fn stream_ids(r: &IMFSourceReader) -> Option<Vec<u32>> {
    use windows::core::Interface;
    let mut raw = std::ptr::null_mut();
    r.GetServiceForStream(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &windows::core::GUID::zeroed(), &IMFMediaSource::IID, &mut raw).ok()?;
    if raw.is_null() {
        return None;
    }
    let src = IMFMediaSource::from_raw(raw);
    let pd = src.CreatePresentationDescriptor().ok()?;
    let mut ids = Vec::new();
    for i in 0..pd.GetStreamDescriptorCount().ok()? {
        let (mut selected, mut sd) = (windows::core::BOOL(0), None);
        pd.GetStreamDescriptorByIndex(i, &mut selected, &mut sd).ok()?;
        ids.push(sd?.GetStreamIdentifier().ok()?);
    }
    Some(ids)
}

/// Les flux audio, dans l'ordre où Media Foundation les numérote.
unsafe fn audio_streams(r: &IMFSourceReader) -> Vec<u32> {
    let mut out = Vec::new();
    for i in 0..64u32 {
        match r.GetNativeMediaType(i, 0) {
            Ok(mt) => {
                if mt.GetGUID(&MF_MT_MAJOR_TYPE).ok() == Some(MFMediaType_Audio) {
                    out.push(i);
                }
            }
            Err(e) if e.code() == MF_E_INVALIDSTREAMNUMBER => break,
            Err(_) => {}
        }
    }
    out
}

/// Les pistes audio dans l'ordre du fichier (la 1 : le mélange, avec les pistes séparées), données par
/// leur numéro de flux. Media Foundation ne les numérote pas dans cet ordre (avec les pistes séparées,
/// son premier flux audio était le micro et le dernier le mélange) : chaque flux est reconnu à la taille
/// de ses premiers paquets, comparée à l'index du fichier ; à défaut à son identifiant (le numéro de
/// piste) ; sinon l'ordre de Media Foundation est pris à l'envers (ce qu'on a constaté).
pub(crate) unsafe fn audio_order(path: &Path) -> Vec<u32> {
    let Ok(r) = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), None) else { return Vec::new() };
    let mf = audio_streams(&r);
    if mf.len() <= 1 {
        return mf;
    }
    let file = crate::mp4tracks::audio_tracks(path, 3000).filter(|f| f.len() == mf.len());
    let mut how = "reversed";
    let mut order = file.as_ref().filter(|f| f.iter().all(|t| !t.1.is_empty())).and_then(|f| match_sizes(&r, &mf, f));
    if order.is_some() {
        how = "packet sizes";
    } else if let (Some(ids), Some(f)) = (stream_ids(&r), file.as_ref()) {
        // l'identifiant de chaque flux, s'il est un numéro de piste du fichier
        let pos: Vec<Option<usize>> = mf.iter().map(|&i| ids.get(i as usize).and_then(|id| f.iter().position(|t| t.0 == *id))).collect();
        let mut seen: Vec<usize> = pos.iter().flatten().copied().collect();
        seen.sort_unstable();
        seen.dedup();
        if seen.len() == mf.len() {
            let mut o: Vec<(usize, u32)> = pos.iter().flatten().copied().zip(mf.iter().copied()).collect();
            o.sort_unstable();
            order = Some(o.into_iter().map(|(_, i)| i).collect());
            how = "track numbers";
        }
    }
    let order = order.unwrap_or_else(|| mf.iter().rev().copied().collect());
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| crate::common::log(&format!("player: audio streams {mf:?} in file order {order:?} (by {how})")));
    order
}

/// Reconnaît chaque flux audio à la taille de ses paquets (comparée à celle des pistes du fichier,
/// `file`, dans l'ordre du fichier). Lit les paquets tels quels (sans les décoder), par blocs, jusqu'à
/// ce que chaque flux ne ressemble qu'à une piste : au début, une piste muette peut être identique à une
/// autre (le mélange et le micro, si le PC se tait). `None` si ça reste ambigu.
unsafe fn match_sizes(r: &IMFSourceReader, mf: &[u32], file: &[(u32, Vec<u32>)]) -> Option<Vec<u32>> {
    let _ = r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false);
    for &i in mf {
        r.SetStreamSelection(i, true).ok()?;
    }
    let max = file.iter().map(|t| t.1.len()).max()?;
    let mut got: Vec<Vec<u32>> = vec![Vec::new(); mf.len()];
    let mut ended = vec![false; mf.len()];
    let mut next_check = 100;
    for _ in 0..(max + 50) * mf.len() {
        let (mut idx, mut flags, mut sample) = (0u32, 0u32, None);
        if r.ReadSample(MF_SOURCE_READER_ANY_STREAM.0 as u32, 0, Some(&mut idx), Some(&mut flags), None, Some(&mut sample)).is_err() {
            break;
        }
        let Some(k) = mf.iter().position(|&m| m == idx) else { continue };
        if let Some(smp) = sample {
            if got[k].len() < max {
                got[k].push(smp.GetTotalLength().unwrap_or(0));
            }
        }
        if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
            ended[k] = true;
        }
        let least = got.iter().map(|g| g.len()).min().unwrap_or(0);
        let done = ended.iter().all(|e| *e) || got.iter().all(|g| g.len() >= max);
        if least >= next_check || done {
            next_check = least + 100;
            // chaque flux : les pistes dont les premières tailles sont les mêmes
            let fits: Vec<Vec<usize>> = got
                .iter()
                .map(|g| {
                    (0..file.len())
                        .filter(|&t| {
                            let l = g.len().min(file[t].1.len());
                            l > 0 && g[..l] == file[t].1[..l]
                        })
                        .collect()
                })
                .collect();
            if fits.iter().all(|f| f.len() == 1) {
                let mut order = vec![u32::MAX; file.len()];
                for (k, f) in fits.iter().enumerate() {
                    order[f[0]] = mf[k];
                }
                if order.iter().all(|&o| o != u32::MAX) {
                    return Some(order);
                }
                return None;
            }
            if fits.iter().any(|f| f.is_empty()) || done {
                return None;
            }
        }
    }
    None
}

/// Lecteur de la piste audio et sortie vers les haut-parleurs (dans le fil du son).
struct AudioOut {
    r: IMFSourceReader,
    /// numéro de la piste lue
    stream: u32,
    rate: u32,
    ch: usize,
    client: windows::Win32::Media::Audio::IAudioClient,
    render: windows::Win32::Media::Audio::IAudioRenderClient,
    frames: u32,
    /// échantillons décodés pas encore joués (entrelacés), déjà à la vitesse de lecture
    queue: std::collections::VecDeque<f32>,
    /// la vitesse de lecture, sans changer la hauteur du son
    stretch: crate::stretch::Stretch,
    /// morceau décodé, avant le changement de vitesse
    raw: Vec<f32>,
    volume: f32,
    ended: bool,
    /// délai de la carte son (secondes) : le son mis dans son tampon s'entend après
    latency: f64,
}

impl AudioOut {
    fn open(path: &Path, stream: u32, volume: f32, speed: f64) -> Option<AudioOut> {
        use windows::Win32::{
            Media::Audio::{eConsole, eRender, IAudioClient, IAudioRenderClient, IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, WAVEFORMATEX},
            System::Com::{CoCreateInstance, CLSCTX_ALL},
        };
        init();
        unsafe {
            // la piste audio, décodée en nombres flottants
            let r = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), None).ok()?;
            let _ = r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false);
            r.SetStreamSelection(stream, true).ok()?;
            let mt = MFCreateMediaType().ok()?;
            mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).ok()?;
            mt.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float).ok()?;
            r.SetCurrentMediaType(stream, None, &mt).ok()?;
            let cur = r.GetCurrentMediaType(stream).ok()?;
            let rate = cur.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND).ok()?;
            let ch = cur.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).ok()?.clamp(1, 8);
            // sortie : le système convertit vers le format de la carte son
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let dev = en.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
            let client: IAudioClient = dev.Activate(CLSCTX_ALL, None).ok()?;
            let wfx = WAVEFORMATEX {
                wFormatTag: 3, // WAVE_FORMAT_IEEE_FLOAT
                nChannels: ch as u16,
                nSamplesPerSec: rate,
                nAvgBytesPerSec: rate * ch * 4,
                nBlockAlign: (ch * 4) as u16,
                wBitsPerSample: 32,
                cbSize: 0,
            };
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, 2_000_000, 0, &wfx, None).ok()?;
            let frames = client.GetBufferSize().ok()?;
            let render: IAudioRenderClient = client.GetService().ok()?;
            let stretch = crate::stretch::Stretch::new(ch as usize, rate, speed);
            let latency = client.GetStreamLatency().map(|l| l as f64 / 1e7).unwrap_or(0.0).clamp(0.0, 0.2);
            Some(AudioOut { r, stream, rate, ch: ch as usize, client, render, frames, queue: Default::default(), stretch, raw: Vec::new(), volume, ended: false, latency })
        }
    }

    /// Repart de l'instant `t` demandé au moment `at` (la lecture a avancé depuis) : la piste est relue
    /// depuis là, l'ancien son est jeté.
    fn restart(&mut self, t: f64, at: Instant) {
        let speed = self.stretch.speed();
        let then = at.elapsed();
        let t = t + then.as_secs_f64() * speed;
        unsafe {
            let _ = self.client.Stop();
            let _ = self.client.Reset();
            let pos = PROPVARIANT::from((t.max(0.0) * 1e7) as i64);
            let _ = self.r.SetCurrentPosition(&windows::core::GUID::zeroed(), &pos);
        }
        self.queue.clear();
        self.stretch.reset(speed);
        self.ended = false;
        // les premiers morceaux peuvent commencer avant `t` : leur début est sauté
        while !self.ended && self.queue.is_empty() {
            self.decode(Some(t));
        }
        // l'image a continué pendant le déplacement et le premier décodage, et la carte son fera
        // entendre ce son un peu plus tard : autant de son sauté au début. Sans ça, le son partait en
        // retard sur l'image, d'autant plus que la lecture est rapide (×4 : 4 fois ce délai). La file est
        // déjà à la vitesse de lecture : une seconde de file, une seconde entendue.
        let late = (at.elapsed() - then).as_secs_f64() + self.latency;
        let drop = (late * self.rate as f64) as usize * self.ch;
        while !self.ended && self.queue.len() < drop + self.ch {
            self.decode(None);
        }
        self.queue.drain(..drop.min(self.queue.len()));
        self.fill();
        unsafe {
            let _ = self.client.Start();
        }
    }

    /// Décode le morceau suivant de la piste dans la file (en sautant ce qui précède `from`).
    fn decode(&mut self, from: Option<f64>) {
        unsafe {
            let (mut flags, mut ts, mut sample) = (0u32, 0i64, None);
            if self.r.ReadSample(self.stream, 0, None, Some(&mut flags), Some(&mut ts), Some(&mut sample)).is_err() || flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                self.ended = true;
                return;
            }
            let Some(sample) = sample else { return };
            let Ok(buf) = sample.ConvertToContiguousBuffer() else { return };
            let (mut p, mut len) = (std::ptr::null_mut(), 0u32);
            if buf.Lock(&mut p, None, Some(&mut len)).is_err() {
                return;
            }
            let all = std::slice::from_raw_parts(p as *const f32, len as usize / 4);
            let skip = from.map(|t| ((t - ts as f64 / 1e7) * self.rate as f64).max(0.0) as usize * self.ch).unwrap_or(0);
            if skip < all.len() {
                // à la vitesse de lecture (tel quel à ×1)
                self.stretch.push(&all[skip..]);
                self.raw.clear();
                self.stretch.pull(&mut self.raw);
                self.queue.extend(&self.raw);
            }
            let _ = buf.Unlock();
        }
    }

    /// Donne à la carte son ce qu'elle peut prendre (le volume appliqué au passage).
    fn fill(&mut self) {
        unsafe {
            let pad = self.client.GetCurrentPadding().unwrap_or(self.frames);
            let free = self.frames.saturating_sub(pad) as usize;
            while !self.ended && self.queue.len() < free * self.ch {
                self.decode(None);
            }
            let n = free.min(self.queue.len() / self.ch);
            if n == 0 {
                return;
            }
            let Ok(p) = self.render.GetBuffer(n as u32) else { return };
            let out = std::slice::from_raw_parts_mut(p as *mut f32, n * self.ch);
            let (v, loud) = (self.volume, self.volume > 1.0);
            for (o, s) in out.iter_mut().zip(self.queue.drain(..n * self.ch)) {
                let x = s * v;
                // monté au-dessus de 100 % : les crêtes arrondies au lieu d'être coupées net (le fichier, lui,
                // a une vraie protection)
                *o = if loud && x.abs() > 0.8 { x.signum() * (0.8 + 0.2 * ((x.abs() - 0.8) / 0.2).tanh()) } else { x };
            }
            let _ = self.render.ReleaseBuffer(n as u32, 0);
        }
    }

    fn run(&mut self, rx: mpsc::Receiver<ACmd>) {
        let mut playing = false;
        loop {
            // en pause, on attend la prochaine demande ; en lecture, on nourrit la carte son
            let c = if playing {
                match rx.recv_timeout(Duration::from_millis(10)) {
                    Ok(c) => Some(c),
                    Err(mpsc::RecvTimeoutError::Timeout) => None,
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            } else {
                match rx.recv() {
                    Ok(c) => Some(c),
                    Err(_) => break,
                }
            };
            // les demandes arrivées entre-temps aussi (des changements de vitesse en rafale : une seule
            // reprise, à la dernière, au lieu d'une par demande, chacune avec son retard)
            let mut cmds: Vec<ACmd> = c.into_iter().collect();
            while let Ok(c) = rx.try_recv() {
                cmds.push(c);
            }
            let mut start = None;
            for c in cmds {
                match c {
                    ACmd::Play(t, at) => start = Some((t, at)),
                    ACmd::Rate(r) => self.stretch.reset(r),
                    ACmd::Pause => {
                        unsafe {
                            let _ = self.client.Stop();
                        }
                        playing = false;
                        start = None;
                    }
                    ACmd::Volume(v) => self.volume = v,
                }
            }
            if let Some((t, at)) = start {
                self.restart(t, at);
                playing = true;
            }
            if playing {
                self.fill();
            }
        }
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

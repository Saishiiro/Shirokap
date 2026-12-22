//! La vidéo de l'éditeur, décodée par Windows (Media Foundation, comme la visionneuse) : sa chronologie
//! (le début et la durée de chaque image, en ms), l'image à l'arrêt, les miniatures de la frise. La
//! lecture avec le son passe par le lecteur de la visionneuse (`vdec::Player`).
//!
//! Une vidéo ne tient pas en mémoire comme un GIF : chaque image montrée est décodée à la demande,
//! depuis l'image clé d'avant (une toutes les 2 secondes dans un enregistrement de Shirokap). Les images
//! décodées en route sont gardées : reculer ou avancer image par image ne redécode rien.
//!
//! La mémoire reste mesurée : une dizaine d'images gardées (aucune pendant la lecture), et un décodeur
//! qui ne sert plus depuis un moment est fermé (rouvert à la demande suivante).
use crate::vdec::{Read, Reader};
use eframe::egui::ColorImage;
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Condvar, Mutex},
    time::Duration,
};

/// Ce que l'éditeur sait de la vidéo : sa taille dans le fichier, et ses images.
pub(super) struct Timing {
    pub(super) w: usize,
    pub(super) h: usize,
    pub(super) start: Vec<u32>,
    pub(super) delay: Vec<u32>,
    pub(super) total: u32,
    /// instant de la première image chez Media Foundation (secondes) : le 0 de l'éditeur
    pub(super) t0: f64,
}

/// Lit la chronologie de la vidéo : la durée de chaque image dans l'index du MP4 (à l'image près, même
/// si leur rythme varie), sinon le nombre d'images par seconde annoncé et la durée.
pub(super) fn timing(path: &Path) -> Result<Timing, String> {
    let mut r = Reader::open(path, (64, 64)).ok_or("unreadable")?;
    let t0 = match r.read() {
        Some(Read::Frame(f)) => f.pts,
        _ => return Err("no frame".into()),
    };
    let (nw, nh) = r.native;
    let secs: Vec<f64> = match crate::mp4tracks::video_timing(path) {
        Some((scale, d)) => d.iter().map(|&x| x as f64 / scale as f64).collect(),
        None => {
            let fps = if r.fps > 1.0 { r.fps } else { 30.0 };
            let n = ((r.duration - t0).max(0.0) * fps).round().max(1.0) as usize;
            vec![1.0 / fps; n]
        }
    };
    if secs.len() > 10_000_000 {
        return Err("too long".into());
    }
    // en ms, arrondies : toujours au moins 1 ms par image
    let mut start: Vec<u32> = Vec::with_capacity(secs.len());
    let mut acc = 0.0f64;
    for d in &secs {
        let s = (acc * 1000.0).round() as u32;
        start.push(start.last().map_or(s, |&l| s.max(l + 1)));
        acc += d.max(0.0);
    }
    let last = *start.last().ok_or("no frame")?;
    let total = ((acc * 1000.0).round() as u32).max(last + 1);
    let delay: Vec<u32> = start.windows(2).map(|w| w[1] - w[0]).chain(std::iter::once(total - last)).collect();
    Ok(Timing { w: nw as usize, h: nh as usize, start, delay, total, t0 })
}

/// L'image de la vidéo qui correspond à l'instant `pts` de Media Foundation : celle dont le début est le
/// plus proche.
fn index_of(start: &[u32], t0: f64, pts: f64) -> usize {
    let ms = (pts - t0) * 1000.0;
    let i = start.partition_point(|&s| (s as f64) < ms);
    if i == 0 {
        0
    } else if i >= start.len() || ms - start[i - 1] as f64 <= start[i] as f64 - ms {
        i - 1
    } else {
        i
    }
}

/// Une demande en attente pour un fil de décodage, la lecture qui commence (les images gardées ne
/// servent plus), et la fermeture de l'éditeur.
struct Ask<T> {
    want: T,
    flush: bool,
    closed: bool,
}

type Shared<T> = Arc<(Mutex<Ask<T>>, Condvar)>;

fn shared<T>(want: T) -> Shared<T> {
    Arc::new((Mutex::new(Ask { want, flush: false, closed: false }), Condvar::new()))
}

/// Sans demande depuis ce temps, le décodeur de l'image à l'arrêt est fermé (et ses images oubliées) ;
/// celui des miniatures plus vite : elles arrivent par vagues (ouverture, zoom, défilement).
const STILL_IDLE: Duration = Duration::from_secs(20);
const THUMB_IDLE: Duration = Duration::from_secs(3);

fn close<T>(s: &Shared<T>) {
    if let Ok(mut g) = s.0.lock() {
        g.closed = true;
    }
    s.1.notify_all();
}

/// L'image à l'arrêt : un fil décode l'image demandée (la dernière demande seulement, les autres sont
/// dépassées) et garde les dernières images décodées.
pub(super) struct Stills {
    ask: Shared<Option<usize>>,
    rx: mpsc::Receiver<(usize, ColorImage)>,
    /// dernière image demandée
    pub(super) asked: Option<usize>,
}

impl Stills {
    pub(super) fn open(path: &Path, start: Arc<Vec<u32>>, t0: f64) -> Stills {
        let ask = shared(None);
        let (tx, rx) = mpsc::channel();
        let (a, path) = (ask.clone(), path.to_path_buf());
        std::thread::spawn(move || {
            crate::common::thread_role("video edit frames");
            still_loop(&path, &start, t0, &a, &tx);
        });
        Stills { ask, rx, asked: None }
    }

    /// Demande l'image `k` (rien si c'est déjà la dernière demandée).
    pub(super) fn ask(&mut self, k: usize) {
        if self.asked == Some(k) {
            return;
        }
        self.asked = Some(k);
        if let Ok(mut g) = self.ask.0.lock() {
            g.want = Some(k);
        }
        self.ask.1.notify_all();
    }

    /// La lecture commence : les images gardées ne servent plus (elles seront décodées de nouveau à
    /// l'arrêt suivant), la mémoire est rendue.
    pub(super) fn flush(&mut self) {
        self.asked = None;
        if let Ok(mut g) = self.ask.0.lock() {
            g.want = None;
            g.flush = true;
        }
        self.ask.1.notify_all();
    }

    /// L'image arrivée pour la dernière demande, s'il y en a une.
    pub(super) fn take(&mut self) -> Option<ColorImage> {
        let mut out = None;
        while let Ok((k, img)) = self.rx.try_recv() {
            if Some(k) == self.asked {
                out = Some(img);
            }
        }
        out
    }
}

impl Drop for Stills {
    fn drop(&mut self) {
        close(&self.ask);
    }
}

fn still_loop(path: &Path, start: &[u32], t0: f64, ask: &Shared<Option<usize>>, tx: &mpsc::Sender<(usize, ColorImage)>) {
    let mut reader: Option<Reader> = None;
    let mut cache: VecDeque<(usize, ColorImage)> = VecDeque::new();
    // dernière image lue (où en est le décodage), et la fin de la vidéo atteinte
    let mut at: Option<usize> = None;
    let mut ended = false;
    let n = start.len();
    loop {
        let k = {
            let (m, cv) = &**ask;
            let Ok(mut g) = m.lock() else { return };
            loop {
                if g.closed {
                    return;
                }
                if std::mem::take(&mut g.flush) {
                    cache = VecDeque::new();
                }
                if let Some(k) = g.want.take() {
                    break k.min(n - 1);
                }
                let Ok((ng, wait)) = cv.wait_timeout(g, STILL_IDLE) else { return };
                g = ng;
                if wait.timed_out() && reader.is_some() {
                    // plus rien à montrer depuis un moment : le décodeur et les images gardées sont rendus
                    (reader, cache, at) = (None, VecDeque::new(), None);
                }
            }
        };
        if reader.is_none() {
            reader = Reader::open(path, crate::vdec::MAX);
            ended = false;
        }
        let Some(r) = reader.as_mut() else { return };
        // les dernières images décodées : ~96 Mo au plus (une douzaine d'images en 1080p)
        let keep = ((96usize << 20) / (r.w as usize * r.h as usize * 4).max(1)).clamp(6, 48);
        if let Some((_, img)) = cache.iter().find(|c| c.0 == k) {
            if tx.send((k, img.clone())).is_err() {
                return;
            }
            continue;
        }
        let secs = |i: usize| t0 + start[i] as f64 / 1000.0;
        // un peu plus loin (moins de 1,5 s) : le décodage continue ; sinon, depuis l'image clé d'avant
        let near = !ended && at.is_some_and(|a| a < k && start[k] - start[a] < 1500);
        if !near {
            r.seek(secs(k));
            ended = false;
        }
        // seules les images juste avant celle demandée sont recopiées (celles qu'on gardera)
        let from = secs(k.saturating_sub(keep - 1)) - 0.0005;
        let mut got: Option<ColorImage> = None;
        loop {
            match r.read_from(from) {
                Some(Read::Frame(f)) => {
                    let i = index_of(start, t0, f.pts);
                    at = Some(i);
                    if i >= k {
                        got = Some(f.img.clone());
                    }
                    if !cache.iter().any(|c| c.0 == i) {
                        cache.push_back((i, f.img));
                        if cache.len() > keep {
                            cache.pop_front();
                        }
                    }
                    if got.is_some() {
                        break;
                    }
                }
                Some(Read::End) | None => {
                    // la vidéo s'arrête avant : sa dernière image
                    ended = true;
                    got = cache.back().map(|c| c.1.clone());
                    break;
                }
            }
        }
        if let Some(img) = got {
            if tx.send((k, img)).is_err() {
                return;
            }
        }
    }
}

/// Une miniature à faire : l'image, et l'écart permis (ms) — une image clé proche fait l'affaire quand
/// la frise montre beaucoup de temps par miniature (pas besoin de décoder jusqu'à l'image exacte).
pub(super) type ThumbAsk = (usize, u32);

/// Les miniatures de la frise : un fil les décode, petites, dans l'ordre demandé. La liste est
/// remplacée par les miniatures visibles qui manquent dès qu'elle change (une miniature arrivée, la frise
/// déplacée ou zoomée).
pub(super) struct Thumbs {
    ask: Shared<Vec<ThumbAsk>>,
    rx: mpsc::Receiver<(usize, image::RgbaImage)>,
    asked: Vec<ThumbAsk>,
}

/// Taille maximale des miniatures décodées.
const THUMB_MAX: (u32, u32) = (320, 180);

impl Thumbs {
    pub(super) fn open(path: &Path, start: Arc<Vec<u32>>, t0: f64) -> Thumbs {
        let ask = shared(Vec::new());
        let (tx, rx) = mpsc::channel();
        let (a, path): (_, PathBuf) = (ask.clone(), path.to_path_buf());
        std::thread::spawn(move || {
            crate::common::thread_role("video edit thumbnails");
            thumb_loop(&path, &start, t0, &a, &tx);
        });
        Thumbs { ask, rx, asked: Vec::new() }
    }

    /// Les miniatures qui manquent, dans l'ordre (remplace la demande d'avant).
    pub(super) fn want(&mut self, list: Vec<ThumbAsk>) {
        if list == self.asked {
            return;
        }
        if let Ok(mut g) = self.ask.0.lock() {
            g.want = list.clone();
        }
        self.ask.1.notify_all();
        self.asked = list;
    }

    /// Une miniature arrivée.
    pub(super) fn take(&mut self) -> Option<(usize, image::RgbaImage)> {
        self.rx.try_recv().ok()
    }
}

impl Drop for Thumbs {
    fn drop(&mut self) {
        close(&self.ask);
    }
}

fn thumb_loop(path: &Path, start: &[u32], t0: f64, ask: &Shared<Vec<ThumbAsk>>, tx: &mpsc::Sender<(usize, image::RgbaImage)>) {
    let mut reader: Option<Reader> = None;
    let n = start.len();
    let mut at: Option<usize> = None;
    let mut ended = false;
    let mut last: Option<image::RgbaImage> = None;
    loop {
        let (k, tol) = {
            let (m, cv) = &**ask;
            let Ok(mut g) = m.lock() else { return };
            loop {
                if g.closed {
                    return;
                }
                if !g.want.is_empty() {
                    let a = g.want.remove(0);
                    break (a.0.min(n - 1), a.1);
                }
                let Ok((ng, wait)) = cv.wait_timeout(g, THUMB_IDLE) else { return };
                g = ng;
                if wait.timed_out() && reader.is_some() {
                    (reader, at) = (None, None); // toutes les miniatures sont faites : décodeur rendu
                }
            }
        };
        if reader.is_none() {
            reader = Reader::open(path, THUMB_MAX);
            ended = false;
        }
        let Some(r) = reader.as_mut() else { return };
        let secs = |i: usize| t0 + start[i] as f64 / 1000.0;
        let near = !ended && at.is_some_and(|a| a < k && start[k] - start[a] < 2000);
        if !near {
            r.seek(secs(k));
            ended = false;
        }
        let rgba = match r.read_from(secs(k) - tol as f64 / 1000.0 - 0.0005) {
            Some(Read::Frame(f)) => {
                at = Some(index_of(start, t0, f.pts));
                let [w, h] = f.img.size;
                let raw: Vec<u8> = f.img.pixels.iter().flat_map(|c| [c.r(), c.g(), c.b(), 255]).collect();
                image::RgbaImage::from_raw(w as u32, h as u32, raw)
            }
            _ => {
                // plus rien à cet endroit (la fin de la vidéo) : la dernière miniature faite, ou du noir
                ended = true;
                None
            }
        };
        let rgba = rgba.or_else(|| last.clone()).unwrap_or_else(|| image::RgbaImage::from_pixel(16, 9, image::Rgba([0, 0, 0, 255])));
        last = Some(rgba.clone());
        if tx.send((k, rgba)).is_err() {
            return;
        }
    }
}

/// Des images de la vidéo l'une après l'autre, dans l'ordre (un GIF tiré de la vidéo), ou une seule (une
/// image gardée), au plus `max` pixels.
pub(super) struct Seq {
    r: Reader,
    start: Arc<Vec<u32>>,
    t0: f64,
    /// dernière image lue, et la fin de la vidéo atteinte
    at: Option<usize>,
    ended: bool,
    last: Option<image::RgbaImage>,
}

impl Seq {
    pub(super) fn open(path: &Path, start: Arc<Vec<u32>>, t0: f64, max: (u32, u32)) -> Option<Seq> {
        Some(Seq { r: Reader::open(path, max)?, start, t0, at: None, ended: false, last: None })
    }

    /// L'image `k`, plus loin que celle d'avant (la même, la dernière de la vidéo si elle s'arrête plus tôt).
    pub(super) fn get(&mut self, k: usize) -> Option<image::RgbaImage> {
        let k = k.min(self.start.len() - 1);
        let secs = self.t0 + self.start[k] as f64 / 1000.0;
        // un peu plus loin : le décodage continue ; sinon, depuis l'image clé d'avant
        let near = !self.ended && self.at.is_some_and(|a| a < k && self.start[k] - self.start[a] < 2500);
        if !near {
            self.r.seek(secs);
            self.ended = false;
        }
        loop {
            // (les images d'avant sont décodées sans être recopiées)
            match self.r.read_from(secs - 0.0015) {
                Some(Read::Frame(f)) => {
                    let i = index_of(&self.start, self.t0, f.pts);
                    self.at = Some(i);
                    if i < k {
                        continue;
                    }
                    let [w, h] = f.img.size;
                    let raw: Vec<u8> = f.img.pixels.iter().flat_map(|c| [c.r(), c.g(), c.b(), 255]).collect();
                    self.last = image::RgbaImage::from_raw(w as u32, h as u32, raw);
                    return self.last.clone();
                }
                Some(Read::End) | None => {
                    self.ended = true;
                    return self.last.clone();
                }
            }
        }
    }
}

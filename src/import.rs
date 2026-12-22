//! Import dans la galerie (bouton « Importer… », ou fichiers glissés sur la fenêtre) : photos, GIF, vidéos
//! et clips sont recopiés dans le dossier des captures. Les originaux restent où ils sont. Dans un fil à
//! part : une vidéo peut peser plusieurs Go.
//!
//! Chaque copie garde la date de l'original (elle se range à cette date dans la galerie) et n'apparaît
//! qu'une fois complète : elle est d'abord écrite sous un nom caché. Un clip reste un clip, sa marque est
//! dans le fichier (voir `common::is_clip`). Les images WebP et BMP sont converties en PNG, une WebP
//! animée en GIF.

use crate::common::{is_video, log, thread_role};
use std::{
    fs,
    io::{BufReader, Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc, Arc,
    },
    time::{Instant, SystemTime},
};

/// Extensions proposées par la fenêtre « Importer… ».
pub const EXTENSIONS: [&str; 11] = ["png", "jpg", "jpeg", "jfif", "gif", "webp", "bmp", "mp4", "m4v", "mov", "dib"];

/// Ce qui a été fait.
#[derive(Default)]
pub struct Report {
    /// fichiers ajoutés à la galerie
    pub added: Vec<PathBuf>,
    /// déjà dans la galerie (le même fichier, ou une copie faite avant)
    pub known: Vec<PathBuf>,
    /// ignorés : pas un format de la galerie
    pub refused: usize,
    /// pas pu être lus ou écrits (le détail est dans le journal)
    pub failed: usize,
    pub cancelled: bool,
}

pub struct Job {
    rx: mpsc::Receiver<Report>,
    stop: Arc<AtomicBool>,
    done: Arc<AtomicU64>,
    total: u64,
    pub since: Instant,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Job {
    /// Copie `files` dans `dir`. `wake` : à la fin, réveille la fenêtre.
    pub fn start(files: Vec<PathBuf>, dir: PathBuf, wake: impl FnOnce() + Send + 'static) -> Job {
        let total = files.iter().filter_map(|p| fs::metadata(p).ok()).map(|m| m.len()).sum::<u64>().max(1);
        let (tx, rx) = mpsc::channel();
        let (stop, done) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicU64::new(0)));
        let (s, d) = (stop.clone(), done.clone());
        let thread = std::thread::spawn(move || {
            thread_role("import");
            let _ = tx.send(run(&files, &dir, &s, &d));
            wake();
        });
        Job { rx, stop, done, total, since: Instant::now(), thread: Some(thread) }
    }

    /// Avancement, de 0 à 1.
    pub fn progress(&self) -> f32 {
        (self.done.load(Ordering::Relaxed) as f64 / self.total as f64).min(1.0) as f32
    }

    /// Abandonne : ce qui est déjà importé reste, le fichier en cours est effacé.
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Release);
    }

    /// Terminé ?
    pub fn result(&self) -> Option<Report> {
        match self.rx.try_recv() {
            Ok(r) => Some(r),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Report::default()),
        }
    }
}

/// La galerie se ferme : l'import s'arrête, sans laisser de fichier à moitié écrit.
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

enum One {
    Added(PathBuf),
    Known(PathBuf),
    Refused,
}

fn run(files: &[PathBuf], dir: &Path, stop: &AtomicBool, done: &AtomicU64) -> Report {
    let mut r = Report::default();
    let _ = fs::create_dir_all(dir);
    clean_leftovers(dir);
    let mut before = 0;
    for p in files {
        if stop.load(Ordering::Acquire) {
            r.cancelled = true;
            break;
        }
        let size = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        match one(p, dir, stop, done) {
            Ok(One::Added(d)) => r.added.push(d),
            Ok(One::Known(d)) => r.known.push(d),
            Ok(One::Refused) => r.refused += 1,
            Err(_) if stop.load(Ordering::Acquire) => {
                r.cancelled = true;
                break;
            }
            Err(e) => {
                log(&format!("import: {} : {e}", p.display()));
                r.failed += 1;
            }
        }
        before += size;
        done.store(before, Ordering::Relaxed);
    }
    r
}

/// Ce qu'il faut faire d'un fichier : le recopier avec cette extension, ou le convertir.
enum Kind {
    Copy(&'static str),
    Convert(image::ImageFormat),
}

/// D'après le contenu pour les images (sur le web, une « .jpg » est souvent une WebP, que la galerie ne
/// saurait pas ouvrir sous ce nom), d'après l'extension pour les vidéos.
fn kind(p: &Path) -> Result<Option<Kind>, String> {
    let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("").to_lowercase();
    if is_video(p) {
        return Ok(["mp4", "m4v", "mov"].into_iter().find(|e| *e == ext).map(Kind::Copy));
    }
    if !p.is_file() || !EXTENSIONS.contains(&ext.as_str()) {
        return Ok(None);
    }
    let mut head = Vec::new();
    fs::File::open(p).and_then(|f| f.take(64).read_to_end(&mut head)).map_err(|e| e.to_string())?;
    use image::ImageFormat::*;
    Ok(match image::guess_format(&head).map_err(|e| e.to_string())? {
        Png => Some(Kind::Copy("png")),
        Jpeg => Some(Kind::Copy("jpg")),
        Gif => Some(Kind::Copy("gif")),
        f @ (WebP | Bmp) => Some(Kind::Convert(f)),
        _ => None,
    })
}

fn one(p: &Path, dir: &Path, stop: &AtomicBool, done: &AtomicU64) -> Result<One, String> {
    // déjà dans le dossier des captures (glissé depuis l'Explorateur) : rien à copier
    let same = |a: &Path, b: &Path| matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b);
    if p.is_file() && p.ancestors().skip(1).take(2).any(|a| same(a, dir)) {
        return Ok(if kind(p)?.is_some() { One::Known(p.to_path_buf()) } else { One::Refused });
    }
    let Some(k) = kind(p)? else { return Ok(One::Refused) };
    let meta = fs::metadata(p).map_err(|e| e.to_string())?;
    let date = meta.modified().map_err(|e| e.to_string())?;
    let stem = p.file_stem().map(|s| s.to_string_lossy().trim_start_matches('.').to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| "import".into());
    let tmp = dir.join(format!(".import-{}.part", std::process::id()));
    let ext = match &k {
        Kind::Copy(e) => e,
        Kind::Convert(f) if *f == image::ImageFormat::WebP && animated(p) => "gif",
        Kind::Convert(_) => "png",
    };
    // importé une deuxième fois : la copie d'avant a la même date (et la même taille, si rien n'a été converti)
    let is_copy = |d: &Path| {
        let size_ok = |m: &fs::Metadata| matches!(k, Kind::Convert(_)) || m.len() == meta.len();
        fs::metadata(d).is_ok_and(|m| size_ok(&m) && m.modified().is_ok_and(|t| close(t, date)))
    };
    let mut dest = dir.join(format!("{stem}.{ext}"));
    let mut n = 2;
    while dest.exists() {
        if is_copy(&dest) {
            return Ok(One::Known(dest));
        }
        dest = dir.join(format!("{stem}_{n}.{ext}"));
        n += 1;
    }
    let r = match k {
        Kind::Copy(_) => copy(p, &tmp, stop, done),
        Kind::Convert(_) if ext == "gif" => webp_to_gif(p, &tmp, stop),
        Kind::Convert(f) => to_png(p, f, &tmp),
    }
    .and_then(|_| {
        let f = fs::OpenOptions::new().write(true).open(&tmp).map_err(|e| e.to_string())?;
        f.set_modified(date).map_err(|e| e.to_string())?;
        drop(f);
        fs::rename(&tmp, &dest).map_err(|e| e.to_string())
    });
    if let Err(e) = r {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    if is_video(&dest) {
        crate::vdec::make_thumb(&dest); // sa vignette et sa durée, prêtes pour la grille
    }
    Ok(One::Added(dest))
}

/// La même date, à 2 secondes près (les clés USB en FAT arrondissent).
fn close(a: SystemTime, b: SystemTime) -> bool {
    a.duration_since(b).or_else(|_| b.duration_since(a)).is_ok_and(|d| d.as_secs() <= 2)
}

fn copy(src: &Path, dst: &Path, stop: &AtomicBool, done: &AtomicU64) -> Result<(), String> {
    let e = |e: std::io::Error| e.to_string();
    let (mut a, mut b) = (fs::File::open(src).map_err(e)?, fs::File::create(dst).map_err(e)?);
    let mut buf = vec![0u8; 1 << 20];
    loop {
        if stop.load(Ordering::Acquire) {
            return Err("cancelled".into());
        }
        let n = a.read(&mut buf).map_err(e)?;
        if n == 0 {
            break;
        }
        b.write_all(&buf[..n]).map_err(e)?;
        done.fetch_add(n as u64, Ordering::Relaxed);
    }
    b.flush().map_err(e)
}

fn to_png(src: &Path, f: image::ImageFormat, dst: &Path) -> Result<(), String> {
    let r = BufReader::new(fs::File::open(src).map_err(|e| e.to_string())?);
    let img = image::load(r, f).map_err(|e| e.to_string())?;
    // (la transparence est gardée)
    img.save_with_format(dst, image::ImageFormat::Png).map_err(|e| e.to_string())
}

fn webp(p: &Path) -> Result<image::codecs::webp::WebPDecoder<BufReader<fs::File>>, String> {
    image::codecs::webp::WebPDecoder::new(BufReader::new(fs::File::open(p).map_err(|e| e.to_string())?)).map_err(|e| e.to_string())
}

fn animated(p: &Path) -> bool {
    webp(p).is_ok_and(|d| d.has_animation())
}

fn webp_to_gif(src: &Path, dst: &Path, stop: &AtomicBool) -> Result<(), String> {
    use image::{AnimationDecoder, ImageDecoder};
    let d = webp(src)?;
    let (w, h) = d.dimensions();
    let mut out = crate::gif::GifWriter::new(dst, w, h)?;
    let mut t = 0.0;
    for f in d.into_frames() {
        if stop.load(Ordering::Acquire) {
            return Err("cancelled".into());
        }
        let f = f.map_err(|e| e.to_string())?;
        let (n, div) = f.delay().numer_denom_ms();
        let mut px = f.into_buffer().into_raw();
        // les GIF de Shirokap sont opaques : fond blanc sous les parties transparentes
        for c in px.chunks_exact_mut(4) {
            let a = c[3] as u32;
            for v in &mut c[..3] {
                *v = ((*v as u32 * a + 255 * (255 - a) + 127) / 255) as u8;
            }
            c[3] = 255;
        }
        out.push(t, px)?;
        t += (n as f64 / div.max(1) as f64 / 1000.0).max(0.02);
    }
    out.finish(t)?.flush().map_err(|e| e.to_string())
}

/// Un import interrompu net (PC éteint) a pu laisser un fichier à moitié écrit.
fn clean_leftovers(dir: &Path) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if n.starts_with(".import-") && n.ends_with(".part") {
            let _ = fs::remove_file(e.path());
        }
    }
}

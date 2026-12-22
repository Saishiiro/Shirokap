//! Ce qu'on tire d'une vidéo dans l'éditeur sans la réenregistrer : l'image affichée gardée comme capture, et
//! un passage en GIF. Les deux montrent ce qu'on voit : recadrage, annotations, et pour le GIF la vitesse
//! finale.
use super::video::Seq;
use crate::montage::Edit;
use crate::vexport::CANCELLED;
use eframe::egui;
use image::{imageops, RgbaImage};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};

/// Durée maximale d'un GIF (ms), comme pour « Zone → GIF ».
pub(super) const MAX_MS: u32 = 60_000;

/// La vidéo : son fichier, ses images (début et durée, ms), l'instant de la première, sa taille.
pub(super) struct Source {
    pub(super) path: PathBuf,
    pub(super) start: Arc<Vec<u32>>,
    pub(super) delay: Vec<u32>,
    pub(super) t0: f64,
    pub(super) size: (u32, u32),
}

/// L'image `k` comme on la voit dans l'éditeur, dans la définition de la vidéo.
pub(super) fn picture(s: &Source, edit: &Edit, k: usize) -> Result<RgbaImage, String> {
    let mut seq = Seq::open(&s.path, s.start.clone(), s.t0, (u32::MAX, u32::MAX)).ok_or("unreadable")?;
    let mut img = seq.get(k).ok_or("no frame")?;
    let size = (img.width() as usize, img.height() as usize);
    crate::overlay::stamp(&crate::overlay::stamps(&edit.notes, s.size, size), s.start[k.min(s.start.len() - 1)], edit.speed, &mut img);
    Ok(cropped(img, edit, s.size))
}

/// La zone gardée de `img`, une image de la vidéo peut-être réduite (`frame` : sa vraie taille).
fn cropped(img: RgbaImage, edit: &Edit, frame: (u32, u32)) -> RgbaImage {
    let Some(c) = edit.crop else { return img };
    let (w, h) = img.dimensions();
    let (kx, ky) = (w as f64 / frame.0.max(1) as f64, h as f64 / frame.1.max(1) as f64);
    let at = |v: u32, k: f64, m: u32| ((v as f64 * k).round() as u32).min(m);
    let (x, y) = (at(c[0], kx, w - 1), at(c[1], ky, h - 1));
    let (x1, y1) = (at(c[0] + c[2], kx, w).max(x + 1), at(c[1] + c[3], ky, h).max(y + 1));
    imageops::crop_imm(&img, x, y, x1 - x, y1 - y).to_image()
}

/// Les images du GIF : quand chacune se montre (secondes) et quelle image de la vidéo, et la durée du GIF.
/// `edit` : seulement ce qui doit y être.
fn schedule(edit: &Edit, start: &[u32], delay: &[u32], fps: u32) -> (Vec<(f64, usize)>, f64) {
    let frames = edit.frames(start, delay);
    let len = (edit.len() as f64 / edit.speed as f64).min(MAX_MS as f64) / 1000.0;
    let fps = fps.clamp(1, 50) as f64;
    let mut out: Vec<(f64, usize)> = Vec::new();
    for j in 0.. {
        let t = j as f64 / fps;
        if frames.is_empty() || (t >= len - 0.001 && j > 0) {
            break;
        }
        let at = t * 1000.0 * edit.speed as f64;
        let i = frames.partition_point(|f| f.at as f64 <= at + 0.5).saturating_sub(1);
        // une vidéo à moins d'images par seconde que le GIF : la même image reste, sans être répétée
        if out.last().map(|l| l.1) != Some(frames[i].src) {
            out.push((t, frames[i].src));
        }
    }
    (out, len)
}

/// Les images du GIF telles qu'elles seront écrites : décodées, annotées, recadrées, à sa taille.
struct Frames<'a> {
    seq: Seq,
    src: &'a Source,
    edit: &'a Edit,
    size: (u32, u32),
    stamps: Option<Vec<crate::overlay::Stamp>>,
}

impl<'a> Frames<'a> {
    fn open(src: &'a Source, edit: &'a Edit, width: u32) -> Result<Frames<'a>, String> {
        let [_, _, cw, ch] = edit.crop.unwrap_or([0, 0, src.size.0, src.size.1]);
        let w = width.clamp(1, cw.max(1));
        let h = ((ch as f64 * w as f64 / cw.max(1) as f64).round() as u32).max(1);
        // décodée deux fois plus grande que le GIF si la vidéo l'est : réduite avec soin ensuite, et bien plus
        // rapide que de partir de la pleine taille
        let k = (2.0 * w as f64 / cw.max(1) as f64).min(1.0);
        let max = ((src.size.0 as f64 * k).ceil() as u32 + 1, (src.size.1 as f64 * k).ceil() as u32 + 1);
        let seq = Seq::open(&src.path, src.start.clone(), src.t0, max).ok_or("unreadable")?;
        Ok(Frames { seq, src, edit, size: (w, h), stamps: None })
    }

    /// Celle tirée de l'image `k` de la vidéo.
    fn get(&mut self, k: usize) -> Result<RgbaImage, String> {
        let mut img = self.seq.get(k).ok_or("no frame")?;
        if !self.edit.notes.is_empty() {
            let size = (img.width() as usize, img.height() as usize);
            let st = self.stamps.get_or_insert_with(|| crate::overlay::stamps(&self.edit.notes, self.src.size, size));
            crate::overlay::stamp(st, self.src.start[k], self.edit.speed, &mut img);
        }
        let img = cropped(img, self.edit, self.src.size);
        let (w, h) = self.size;
        Ok(if img.dimensions() != (w, h) { imageops::resize(&img, w, h, imageops::FilterType::Triangle) } else { img })
    }
}

/// Écrit `edit` en GIF de `width` pixels de large (au plus la largeur gardée) et `fps` images par seconde.
pub(super) fn write(s: &Source, edit: &Edit, width: u32, fps: u32, dst: &std::path::Path, progress: &AtomicU32, cancel: &AtomicBool) -> Result<PathBuf, String> {
    let (list, len) = schedule(edit, &s.start, &s.delay, fps);
    let mut frames = Frames::open(s, edit, width)?;
    let (w, h) = frames.size;
    let tmp = crate::common::work_file(dst, "gif");
    crate::common::log(&format!("video to GIF: {} image(s), {len:.1} s, {w} x {h}, {fps} per second", list.len()));
    let r = (|| -> Result<RgbaImage, String> {
        let mut gif = crate::gif::GifWriter::new(&tmp, w, h)?.for_video();
        let mut first = None;
        for (i, &(t, k)) in list.iter().enumerate() {
            if cancel.load(Ordering::Acquire) {
                return Err(CANCELLED.into());
            }
            let img = frames.get(k)?;
            if first.is_none() {
                first = Some(img.clone());
            }
            gif.push(t, img.into_raw())?;
            progress.store(((i + 1) * 1000 / list.len()) as u32, Ordering::Release);
        }
        use std::io::Write;
        gif.finish(len)?.flush().map_err(|e| e.to_string())?;
        first.ok_or_else(|| "no frame".to_string())
    })()
    .and_then(|first| std::fs::rename(&tmp, dst).map(|_| first).map_err(|e| e.to_string()));
    match r {
        Ok(first) => {
            crate::common::make_thumb(&first, &crate::common::thumb_path(dst));
            Ok(dst.to_path_buf())
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// Compte les octets écrits, sans rien garder.
struct Tally(std::rc::Rc<std::cell::Cell<u64>>);
impl std::io::Write for Tally {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.set(self.0.get() + b.len() as u64);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Passages mesurés pour estimer le poids d'un GIF, dans l'ordre : répartis dès les premiers.
const PASSES: [usize; 10] = [5, 1, 8, 3, 6, 0, 9, 2, 7, 4];
/// Images d'un passage, et celles du début qui ne comptent pas.
const PASS_LEN: usize = 5;
const PASS_SKIP: usize = 2;

/// Poids estimé (octets) du GIF que `write` ferait : quelques passages, répartis dans toute la durée, sont
/// vraiment encodés, et le reste est compté comme eux. `tell` reçoit une première estimation dès le
/// troisième passage, puis une plus précise à chacun. Un GIF de peu d'images est encodé en entier : son poids
/// est exact.
///
/// Au milieu d'un GIF, une image ne coûte que ce qui a changé. Un passage commence donc par sa première image
/// donnée plusieurs fois : ses couleurs s'affinent, comme elles le seraient à cet endroit du vrai GIF.
/// (Mesuré sur de vraies vidéos : à 10 % près le plus souvent, à 20 % au pire. Un dégradé qui change très
/// lentement pèse plus que prévu.)
pub(super) fn weigh(s: &Source, edit: &Edit, width: u32, fps: u32, stop: &AtomicBool, tell: impl Fn(u64)) -> Result<(), String> {
    let (list, len) = schedule(edit, &s.start, &s.delay, fps);
    let mut frames = Frames::open(s, edit, width)?;
    let (w, h) = frames.size;
    let bytes = std::rc::Rc::new(std::cell::Cell::new(0));
    let writer = || -> Result<_, String> {
        bytes.set(0);
        Ok(crate::gif::GifWriter::to(Tally(bytes.clone()), w, h)?.for_video())
    };
    let mut get = |k: usize| if stop.load(Ordering::Acquire) { Err(CANCELLED.to_string()) } else { frames.get(k).map(|i| i.into_raw()) };
    let n = list.len();
    if n <= PASSES.len() * (PASS_LEN + 1) {
        let mut gif = writer()?;
        for &(t, k) in &list {
            gif.push(t, get(k)?)?;
        }
        gif.finish(len)?;
        tell(bytes.get());
        return Ok(());
    }
    // la première image, entière
    let mut gif = writer()?;
    gif.push(0.0, get(list[0].1)?)?;
    gif.finish(0.1)?;
    let first = bytes.get();
    let mut sum = 0.0;
    for (done, i) in PASSES.into_iter().enumerate() {
        let from = (n * (2 * i + 1) / (2 * PASSES.len())).saturating_sub(PASS_LEN / 2 + 1).min(n - PASS_LEN - 1);
        let mut gif = writer()?;
        let px = get(list[from].1)?;
        for j in 0..6 {
            gif.push(j as f64 / 10.0, px.clone())?;
        }
        let mut before = 0;
        for j in 1..=PASS_LEN {
            gif.push((5 + j) as f64 / 10.0, get(list[from + j].1)?)?;
            if j == PASS_SKIP {
                gif.write_pending()?;
                before = bytes.get();
            }
        }
        gif.write_pending()?;
        sum += (bytes.get() - before) as f64 / (PASS_LEN - PASS_SKIP) as f64;
        if done >= 2 {
            tell(first + (sum / (done + 1) as f64 * (n - 1) as f64) as u64);
        }
    }
    Ok(())
}

/// Le poids estimé, dans la fenêtre « Exporter en GIF » : calculé dans un fil à part, un instant après le
/// dernier changement (un calcul en cours est abandonné).
#[derive(Default)]
pub(super) struct Weight {
    of: Option<(Edit, u32, u32)>,
    due: Option<Instant>,
    rx: Option<mpsc::Receiver<u64>>,
    stop: Arc<AtomicBool>,
    pub(super) bytes: Option<u64>,
}

impl Weight {
    /// À chaque image tant que la fenêtre est ouverte. `auto` : le calcul part tout seul (réglage « Poids
    /// estimé automatique »), sinon il attend `ask`.
    pub(super) fn follow(&mut self, ctx: &egui::Context, auto: bool, edit: &Edit, width: u32, fps: u32, src: impl FnOnce() -> Option<Source>) {
        if self.of.as_ref().is_none_or(|(e, w, f)| (e, *w, *f) != (edit, width, fps)) {
            self.reset();
            self.of = Some((edit.clone(), width, fps));
            self.due = auto.then(|| Instant::now() + Duration::from_millis(300));
        }
        while let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(b) => self.bytes = Some(b),
                Err(mpsc::TryRecvError::Empty) => break,
                // fini (sans résultat, s'il a échoué : « Calculer » revient)
                Err(mpsc::TryRecvError::Disconnected) => self.rx = None,
            }
        }
        let Some(due) = self.due else { return };
        if Instant::now() < due {
            ctx.request_repaint_after(due - Instant::now());
            return;
        }
        self.due = None;
        let Some(src) = src() else { return };
        let (tx, rx) = mpsc::channel();
        let (edit, stop, ctx) = (edit.clone(), self.stop.clone(), ctx.clone());
        std::thread::spawn(move || {
            crate::common::thread_role("GIF weight");
            let r = weigh(&src, &edit, width, fps, &stop, |b| {
                let _ = tx.send(b);
                ctx.request_repaint();
            });
            if let Some(e) = r.err().filter(|e| e != CANCELLED) {
                crate::common::log(&format!("video to GIF: weight not estimated ({e})"));
            }
            drop(tx);
            ctx.request_repaint();
        });
        self.rx = Some(rx);
    }

    /// « Calculer ».
    pub(super) fn ask(&mut self) {
        self.due = Some(Instant::now());
    }

    /// Rien de lancé ni de prévu : c'est à demander.
    pub(super) fn idle(&self) -> bool {
        self.bytes.is_none() && self.due.is_none() && self.rx.is_none()
    }

    /// La fenêtre se ferme, ou un choix a changé : le calcul en cours s'arrête.
    pub(super) fn reset(&mut self) {
        self.stop.store(true, Ordering::Release);
        *self = Weight::default();
    }
}

impl Drop for Weight {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

/// « 45 Mo », « 4,5 Mo » : deux chiffres suffisent, ce n'est qu'une estimation.
pub(super) fn about(bytes: u64) -> String {
    let step = 10u64.pow(bytes.max(1).ilog10().saturating_sub(1));
    let s = crate::common::human((bytes + step / 2) / step * step);
    s.replacen(",0 ", " ", 1).replacen(".0 ", " ", 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn about_two_digits() {
        for (b, want) in [(107_300_000, "110"), (44_600_000, "45"), (4_460_000, "4.5"), (996_000_000, "1"), (4_000_000, "4")] {
            let s = about(b).replace(',', ".");
            assert_eq!(s.split(' ').next(), Some(want), "{b} : {s}");
        }
    }

    #[test]
    fn images_of_the_gif() {
        // 60 images par seconde pendant 2 s
        let start: Vec<u32> = (0..120).map(|k| (k as f64 * 1000.0 / 60.0).round() as u32).collect();
        let delay: Vec<u32> = (0..120).map(|k| start.get(k + 1).copied().unwrap_or(2000) - start[k]).collect();
        let mut e = Edit::new(2000);
        let (l, len) = schedule(&e, &start, &delay, 15);
        assert_eq!((l.len(), len), (30, 2.0));
        assert_eq!(l.iter().take(4).map(|x| x.1).collect::<Vec<_>>(), [0, 4, 8, 12]);
        // deux fois plus vite : une seconde, une image sur huit
        e.speed = 2.0;
        let (l, len) = schedule(&e, &start, &delay, 15);
        assert_eq!((l.len(), len), (15, 1.0));
        assert_eq!(l[1].1, 8);
        // un passage enlevé n'y est pas
        e.speed = 1.0;
        e.pieces = vec![(0, 500), (1500, 2000)];
        let (l, len) = schedule(&e, &start, &delay, 10);
        assert_eq!((l.len(), len), (10, 1.0));
        assert!(l.iter().all(|x| x.1 < 30 || x.1 >= 90));
        // moins d'images dans la vidéo que dans le GIF : jamais deux fois la même
        let slow: Vec<u32> = (0..10).map(|k| k * 200).collect();
        let (l, _) = schedule(&Edit::new(2000), &slow, &[200; 10], 25);
        assert_eq!(l.iter().map(|x| x.1).collect::<Vec<_>>(), (0..10).collect::<Vec<_>>());
        // une minute au plus
        let long: Vec<u32> = (0..1000).map(|k| k * 100).collect();
        assert_eq!(schedule(&Edit::new(100_000), &long, &[100; 1000], 10).1, 60.0);
    }
}

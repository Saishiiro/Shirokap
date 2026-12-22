//! Ce qu'on tire d'une vidéo dans l'éditeur sans la réenregistrer : l'image affichée gardée comme capture, et
//! un passage en GIF. Les deux montrent ce qu'on voit : recadrage, annotations, et pour le GIF la vitesse
//! finale.
use super::video::Seq;
use crate::montage::Edit;
use crate::vexport::CANCELLED;
use image::{imageops, RgbaImage};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Arc,
    },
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

/// Écrit `edit` en GIF de `width` pixels de large (au plus la largeur gardée) et `fps` images par seconde.
pub(super) fn write(s: &Source, edit: &Edit, width: u32, fps: u32, dst: &std::path::Path, progress: &AtomicU32, cancel: &AtomicBool) -> Result<PathBuf, String> {
    let [_, _, cw, ch] = edit.crop.unwrap_or([0, 0, s.size.0, s.size.1]);
    let w = width.clamp(1, cw.max(1));
    let h = ((ch as f64 * w as f64 / cw.max(1) as f64).round() as u32).max(1);
    let (list, len) = schedule(edit, &s.start, &s.delay, fps);
    // décodée deux fois plus grande que le GIF si la vidéo l'est : réduite avec soin ensuite, et bien plus
    // rapide que de partir de la pleine taille
    let k = (2.0 * w as f64 / cw.max(1) as f64).min(1.0);
    let max = ((s.size.0 as f64 * k).ceil() as u32 + 1, (s.size.1 as f64 * k).ceil() as u32 + 1);
    let mut seq = Seq::open(&s.path, s.start.clone(), s.t0, max).ok_or("unreadable")?;
    let tmp = crate::common::work_file(dst, "gif");
    crate::common::log(&format!("video to GIF: {} image(s), {len:.1} s, {w} x {h}, {fps} per second", list.len()));
    let r = (|| -> Result<RgbaImage, String> {
        let mut gif = crate::gif::GifWriter::new(&tmp, w, h)?.for_video();
        let (mut stamps, mut first) = (None, None);
        for (i, &(t, k)) in list.iter().enumerate() {
            if cancel.load(Ordering::Acquire) {
                return Err(CANCELLED.into());
            }
            let mut img = seq.get(k).ok_or("no frame")?;
            if !edit.notes.is_empty() {
                let size = (img.width() as usize, img.height() as usize);
                let st = stamps.get_or_insert_with(|| crate::overlay::stamps(&edit.notes, s.size, size));
                crate::overlay::stamp(st, s.start[k], edit.speed, &mut img);
            }
            let mut img = cropped(img, edit, s.size);
            if img.dimensions() != (w, h) {
                img = imageops::resize(&img, w, h, imageops::FilterType::Triangle);
            }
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

#[cfg(test)]
mod tests {
    use super::*;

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

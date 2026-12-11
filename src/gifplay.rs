//! Lecture d'un GIF animé, image par image, dans un fil à part : seule l'image en cours est en mémoire,
//! même pour un long GIF. Utilisé par la visionneuse de la galerie et les captures épinglées : leur
//! texture (la première image du GIF) est mise à jour au rythme de l'animation.
use eframe::egui;
use image::AnimationDecoder;
use std::{
    path::Path,
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};

pub struct GifPlayer {
    rx: Receiver<(egui::ColorImage, Duration)>,
    until: Instant,
    alive: bool,
}

impl GifPlayer {
    /// Commence la lecture si `path` est un GIF ; s'il n'a qu'une image, la lecture s'arrête d'elle-même.
    pub fn open(path: &Path) -> Option<Self> {
        if !crate::common::is_gif(path) {
            return None;
        }
        // une image d'avance au plus : le fil attend que l'interface la prenne
        let (tx, rx) = mpsc::sync_channel(1);
        let p = path.to_path_buf();
        std::thread::spawn(move || {
            // en boucle, jusqu'à ce que l'interface n'en veuille plus (GifPlayer lâché : envoi refusé)
            loop {
                let Ok(f) = std::fs::File::open(&p) else { return };
                let Ok(dec) = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(f)) else { return };
                let mut n = 0;
                for fr in dec.into_frames() {
                    let Ok(fr) = fr else { return };
                    let (num, den) = fr.delay().numer_denom_ms();
                    let ms = num.checked_div(den).unwrap_or(100);
                    // comme les navigateurs : une durée trop courte (0 ou 1 centième) vaut 100 ms
                    let ms = if ms < 20 { 100 } else { ms };
                    let img = fr.into_buffer();
                    let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                    if tx.send((ci, Duration::from_millis(ms as u64))).is_err() {
                        return;
                    }
                    n += 1;
                }
                if n <= 1 {
                    return; // pas animé : rien de plus à montrer
                }
            }
        });
        Some(Self { rx, until: Instant::now(), alive: true })
    }

    /// À chaque image de l'interface : passe à l'image suivante du GIF quand c'est l'heure, et demande
    /// à être redessiné au bon moment.
    pub fn tick(&mut self, tex: &mut egui::TextureHandle, ctx: &egui::Context, opts: egui::TextureOptions) {
        if !self.alive {
            return;
        }
        let now = Instant::now();
        if now >= self.until {
            match self.rx.try_recv() {
                Ok((img, d)) => {
                    tex.set(img, opts);
                    self.until = now + d;
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(10)); // l'image suivante arrive
                    return;
                }
                Err(TryRecvError::Disconnected) => {
                    self.alive = false;
                    return;
                }
            }
        }
        ctx.request_repaint_after(self.until.saturating_duration_since(now));
    }
}

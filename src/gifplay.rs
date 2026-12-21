//! Lecture d'un GIF animé, image par image, dans un fil à part : seule l'image en cours est en mémoire,
//! même pour un long GIF. Utilisé par la visionneuse de la galerie (et son diaporama), les captures
//! épinglées et l'aperçu flottant : leur texture (la première image du GIF) suit l'animation.
use eframe::egui;
use image::AnimationDecoder;
use std::{
    path::Path,
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};

/// Ce que le fil de lecture envoie.
enum Msg {
    /// durée d'un tour d'animation, et nombre d'images
    Info(Duration, usize),
    /// une image (de la demande `gen`), le moment où elle commence dans le tour, sa durée, et si c'est la
    /// dernière du tour
    Frame(u64, egui::ColorImage, Duration, Duration, bool),
}

pub struct GifPlayer {
    rx: Receiver<Msg>,
    /// demandes de déplacement (instant visé dans le tour, numéro de la demande)
    seek: mpsc::Sender<(Duration, u64)>,
    gen: u64,
    /// image affichée : son début dans le tour et l'instant où elle est apparue
    at: Duration,
    shown_at: Instant,
    until: Instant,
    alive: bool,
    total: Option<Duration>,
    frames: Option<usize>,
    last_shown: bool, // l'image affichée est la dernière du tour
    loops: u32,       // tours entièrement joués
    /// durée de l'image affichée (dans le GIF), et la vitesse de lecture (1 : normale)
    dur: Duration,
    rate: f64,
}

/// Durée d'une image comme la jouent les navigateurs : 0 ou 1 centième vaut 100 ms.
fn frame_ms(cs: u16) -> u64 {
    if cs < 2 {
        100
    } else {
        cs as u64 * 10
    }
}

impl GifPlayer {
    /// Commence la lecture si `path` est un GIF ; s'il n'a qu'une image, la lecture s'arrête d'elle-même.
    pub fn open(path: &Path) -> Option<Self> {
        if !crate::common::is_gif(path) {
            return None;
        }
        // une image d'avance au plus : le fil attend que l'interface la prenne
        let (tx, rx) = mpsc::sync_channel(1);
        let (seek, seek_rx) = mpsc::channel::<(Duration, u64)>();
        let p = path.to_path_buf();
        std::thread::spawn(move || {
            crate::common::thread_role("gif decode");
            // un premier passage rapide (sans recomposer les images) donne la durée d'un tour
            let info = (|| -> Option<(Duration, usize)> {
                let mut opts = gif::DecodeOptions::new();
                opts.set_color_output(gif::ColorOutput::Indexed);
                let mut dec = opts.read_info(std::io::BufReader::new(std::fs::File::open(&p).ok()?)).ok()?;
                let (mut ms, mut n) = (0u64, 0usize);
                while let Ok(Some(f)) = dec.read_next_frame() {
                    ms += frame_ms(f.delay);
                    n += 1;
                }
                Some((Duration::from_millis(ms), n))
            })();
            let Some((total, n)) = info else { return };
            if tx.send(Msg::Info(total, n)).is_err() || n <= 1 {
                return; // pas animé : rien de plus à montrer
            }
            // puis en boucle, jusqu'à ce que l'interface n'en veuille plus (GifPlayer lâché : envoi refusé).
            // Un déplacement relit le GIF depuis le début, sans envoyer les images d'avant l'instant visé
            // (chacune dépend des précédentes).
            let (mut gen, mut skip) = (0u64, Duration::ZERO);
            'tour: loop {
                let Ok(f) = std::fs::File::open(&p) else { return };
                let Ok(dec) = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(f)) else { return };
                let mut start = Duration::ZERO;
                for (k, fr) in dec.into_frames().enumerate() {
                    if let Some((t, g)) = seek_rx.try_iter().last() {
                        (gen, skip) = (g, t);
                        continue 'tour;
                    }
                    let Ok(fr) = fr else { return };
                    let (num, den) = fr.delay().numer_denom_ms();
                    let ms = num.checked_div(den).unwrap_or(100);
                    let d = Duration::from_millis(if ms < 20 { 100 } else { ms } as u64);
                    if start + d <= skip {
                        start += d;
                        continue;
                    }
                    skip = Duration::ZERO;
                    let img = fr.into_buffer();
                    let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                    if tx.send(Msg::Frame(gen, ci, start, d, k + 1 == n)).is_err() {
                        return;
                    }
                    start += d;
                }
            }
        });
        Some(Self { rx, seek, gen: 0, at: Duration::ZERO, shown_at: Instant::now(), until: Instant::now(), alive: true, total: None, frames: None, last_shown: false, loops: 0, dur: Duration::ZERO, rate: 1.0 })
    }

    /// Où en est l'animation dans son tour.
    pub fn position(&self) -> Duration {
        self.at + self.shown_at.elapsed().min(self.until.saturating_duration_since(self.shown_at)).mul_f64(self.rate)
    }

    /// Vitesse de lecture (1 : normale, 2 : deux fois plus vite…). L'image affichée finit plus tôt ou
    /// plus tard, à partir de là où elle en est.
    pub fn set_rate(&mut self, rate: f64) {
        let rate = rate.clamp(0.1, 4.0);
        if (rate - self.rate).abs() < 1e-9 {
            return;
        }
        let now = Instant::now();
        // le temps déjà passé sur l'image (dans le GIF), et ce qu'il en reste, à la nouvelle vitesse
        let done = (self.position().saturating_sub(self.at)).min(self.dur);
        self.rate = rate;
        self.shown_at = now.checked_sub(done.div_f64(rate)).unwrap_or(now);
        self.until = now + (self.dur - done).div_f64(rate);
    }

    /// Avance ou recule de `secs` dans le tour (sans en sortir : au début ou à la fin au plus).
    pub fn skip(&mut self, secs: f64) {
        let Some(total) = self.total.filter(|_| self.alive && self.frames.unwrap_or(0) > 1) else { return };
        let t = (self.position().as_secs_f64() + secs).clamp(0.0, (total.as_secs_f64() - 0.001).max(0.0));
        self.gen += 1;
        let _ = self.seek.send((Duration::from_secs_f64(t), self.gen));
        self.until = Instant::now(); // la prochaine image arrive tout de suite
    }

    /// Durée d'un tour d'animation, une fois connue.
    pub fn total(&self) -> Option<Duration> {
        self.total
    }

    /// Le GIF a-t-il été joué en entier au moins une fois ? (Vrai aussi s'il n'est pas animé ou illisible.)
    pub fn played_once(&self) -> bool {
        self.loops > 0 || self.frames.is_some_and(|n| n <= 1) || !self.alive
    }

    /// À chaque image de l'interface : passe à l'image suivante du GIF quand c'est l'heure, et demande
    /// à être redessiné au bon moment.
    pub fn tick(&mut self, tex: &mut egui::TextureHandle, ctx: &egui::Context, opts: egui::TextureOptions) {
        if !self.alive {
            return;
        }
        let now = Instant::now();
        if now >= self.until {
            loop {
                match self.rx.try_recv() {
                    Ok(Msg::Info(t, n)) => {
                        self.total = Some(t);
                        self.frames = Some(n);
                        continue;
                    }
                    Ok(Msg::Frame(g, ..)) if g != self.gen => continue, // d'avant un déplacement
                    Ok(Msg::Frame(_, img, start, d, last)) => {
                        if self.last_shown {
                            self.loops += 1; // la dernière image du tour a fini d'être affichée
                        }
                        // même taille : recopiée dans la texture existante plutôt qu'une nouvelle à chaque image
                        if tex.size() == img.size {
                            tex.set_partial([0, 0], img, opts);
                        } else {
                            tex.set(img, opts);
                        }
                        self.until = now + d.div_f64(self.rate);
                        self.dur = d;
                        self.at = start;
                        self.shown_at = now;
                        self.last_shown = last;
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
                break;
            }
        }
        ctx.request_repaint_after(self.until.saturating_duration_since(now));
    }
}

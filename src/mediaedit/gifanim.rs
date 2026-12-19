//! Le GIF de l'éditeur : lu une fois en entier (images brutes, petites pour un GIF enregistré par
//! Shirokap), avec quelques images complètes mises de côté à intervalle régulier : afficher n'importe
//! quel moment ne demande de recomposer que quelques images. À l'enregistrement, chaque image du
//! montage est recomposée, recadrée, redimensionnée, puis écrite (seules les parties qui changent, comme
//! à l'enregistrement d'un GIF).
use crate::montage::Edit;
use gif::DisposalMethod;
use std::path::Path;

/// Une image du GIF telle qu'elle est stockée : les pixels d'un rectangle (indices dans une palette),
/// gardés compressés comme dans le fichier et décompressés seulement pour être affichés. En mémoire,
/// un GIF pèse ainsi à peu près le poids de son fichier, au lieu de 5 à 10 fois plus.
struct Raw {
    left: usize,
    top: usize,
    w: usize,
    h: usize,
    lzw: Vec<u8>, // données LZW, précédées de la taille de code minimale
    interlaced: bool,
    pal: Option<Vec<u8>>,
    transp: Option<u8>,
    dispose: DisposalMethod,
}

impl Raw {
    /// Les indices de palette du rectangle, ligne après ligne (remises dans l'ordre si le GIF est
    /// entrelacé). Un GIF abîmé garde ce qui a pu être lu ; le reste est transparent.
    fn pixels(&self) -> Vec<u8> {
        let n = self.w * self.h;
        let mut out = Vec::with_capacity(n);
        if let Some((&size, data)) = self.lzw.split_first() {
            if (2..=11).contains(&size) {
                let mut dec = weezl::decode::Decoder::new(weezl::BitOrder::Lsb, size);
                let _ = dec.into_vec(&mut out).decode(data);
            }
        }
        out.resize(n, self.transp.unwrap_or(0));
        if !self.interlaced || self.h < 2 {
            return out;
        }
        // entrelacé : les lignes arrivent par passes (toutes les 8 depuis 0, toutes les 8 depuis 4,
        // toutes les 4 depuis 2, toutes les 2 depuis 1)
        let mut rows = vec![0u8; n];
        let mut src = 0;
        for (first, step) in [(0, 8), (4, 8), (2, 4), (1, 2)] {
            for y in (first..self.h).step_by(step) {
                rows[y * self.w..(y + 1) * self.w].copy_from_slice(&out[src * self.w..(src + 1) * self.w]);
                src += 1;
            }
        }
        rows
    }
}

/// L'écran du GIF après une image : ce qu'on voit, et ce qu'il faudra effacer avant la suivante.
#[derive(Clone)]
pub(super) struct State {
    pub(super) canvas: Vec<u8>, // RGBA
    pending: Option<((usize, usize, usize, usize), DisposalMethod)>,
    saved: Option<Vec<u8>>, // pour « revenir à l'image d'avant »
}

pub(super) struct Anim {
    pub(super) w: usize,
    pub(super) h: usize,
    global: Option<Vec<u8>>,
    frames: Vec<Raw>,
    pub(super) start: Vec<u32>, // début de chaque image (ms)
    pub(super) delay: Vec<u32>, // durée de chaque image (ms)
    pub(super) total: u32,
    marks: Vec<(usize, State)>, // images complètes mises de côté
}

impl Anim {
    /// Lit tout le GIF. Refuse un GIF trop lourd pour être modifié ici.
    pub(super) fn load(path: &Path) -> Result<Anim, String> {
        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let mut opts = gif::DecodeOptions::new();
        opts.skip_frame_decoding(true); // les images restent compressées (voir `Raw`)
        let mut dec = opts.read_info(std::io::BufReader::new(file)).map_err(|e| e.to_string())?;
        let (w, h) = (dec.width() as usize, dec.height() as usize);
        if w * h > 50_000_000 {
            return Err("too big".into());
        }
        let global = dec.global_palette().map(|p| p.to_vec());
        let (mut frames, mut start, mut delay) = (Vec::new(), Vec::new(), Vec::new());
        let (mut t, mut bytes) = (0u32, 0usize);
        while let Some(f) = dec.read_next_frame().map_err(|e| e.to_string())? {
            bytes += f.buffer.len();
            if bytes > 400_000_000 {
                return Err("too big".into());
            }
            // comme les navigateurs : une durée de 0 ou 1 centième vaut 100 ms
            let d = if f.delay < 2 { 100 } else { f.delay as u32 * 10 };
            start.push(t);
            delay.push(d);
            t += d;
            frames.push(Raw {
                left: f.left as usize,
                top: f.top as usize,
                w: f.width as usize,
                h: f.height as usize,
                lzw: f.buffer.to_vec(),
                interlaced: f.interlaced,
                pal: f.palette.clone(),
                transp: f.transparent,
                dispose: f.dispose,
            });
        }
        if frames.is_empty() {
            return Err("no frame".into());
        }
        let mut a = Anim { w, h, global, frames, start, delay, total: t, marks: Vec::new() };
        // une image complète mise de côté toutes les `every` images, sans dépasser ~96 Mo
        let n = a.frames.len();
        let every = ((n * w * h * 4) / 96_000_000 + 1).max(1);
        let mut st = a.blank();
        let mut marks = Vec::new();
        for k in 0..n {
            a.step(&mut st, k);
            if k % every == 0 {
                marks.push((k, st.clone()));
            }
        }
        a.marks = marks;
        Ok(a)
    }

    fn blank(&self) -> State {
        State { canvas: vec![0; self.w * self.h * 4], pending: None, saved: None }
    }

    /// Dessine l'image `k` sur l'écran qui montre l'image `k - 1`.
    pub(super) fn step(&self, st: &mut State, k: usize) {
        let w = self.w;
        if let Some(((l, t, rw, rh), d)) = st.pending.take() {
            match d {
                DisposalMethod::Background => {
                    for y in t..(t + rh).min(self.h) {
                        for x in l..(l + rw).min(w) {
                            st.canvas[(y * w + x) * 4..(y * w + x) * 4 + 4].fill(0);
                        }
                    }
                }
                DisposalMethod::Previous => {
                    if let Some(s) = st.saved.take() {
                        st.canvas = s;
                    }
                }
                _ => {}
            }
        }
        let f = &self.frames[k];
        if f.dispose == DisposalMethod::Previous {
            st.saved = Some(st.canvas.clone());
        }
        let pal = f.pal.as_deref().or(self.global.as_deref()).unwrap_or(&[]);
        let idx = f.pixels();
        for row in 0..f.h {
            let y = f.top + row;
            if y >= self.h {
                break;
            }
            for col in 0..f.w {
                let x = f.left + col;
                if x >= w {
                    break;
                }
                let i = idx[row * f.w + col];
                if Some(i) == f.transp {
                    continue;
                }
                let c = i as usize * 3;
                if c + 2 < pal.len() {
                    let o = (y * w + x) * 4;
                    st.canvas[o..o + 4].copy_from_slice(&[pal[c], pal[c + 1], pal[c + 2], 255]);
                }
            }
        }
        st.pending = Some(((f.left, f.top, f.w, f.h), f.dispose));
    }

    /// L'écran à l'image `k`, recomposé depuis l'image complète la plus proche avant elle.
    pub(super) fn state_at(&self, k: usize) -> State {
        let i = self.marks.partition_point(|m| m.0 <= k).saturating_sub(1);
        let (from, mut st) = match self.marks.get(i) {
            Some((m, s)) => (*m + 1, s.clone()),
            None => (0, self.blank()),
        };
        for j in from..=k {
            self.step(&mut st, j);
        }
        st
    }


    /// L'image `canvas` (de la taille du GIF, au temps `t` de la source) avec les annotations visibles
    /// à ce moment, recadrée et redimensionnée comme le veut le montage.
    fn output(&self, canvas: &[u8], edit: &Edit, t: u32) -> image::RgbaImage {
        let mut full = image::RgbaImage::from_raw(self.w as u32, self.h as u32, canvas.to_vec()).unwrap_or_default();
        let none = image::RgbaImage::new(0, 0); // (la gomme n'existe pas ici)
        for n in edit.notes_at(t) {
            crate::annot::apply(&mut full, &none, &n.op);
        }
        let img = match edit.crop {
            Some([x, y, w, h]) => image::imageops::crop_imm(&full, x, y, w, h).to_image(),
            None => full,
        };
        let (ow, oh) = edit.out_size(self.w as u32, self.h as u32);
        if (ow, oh) == img.dimensions() {
            img
        } else {
            image::imageops::resize(&img, ow, oh, image::imageops::FilterType::Triangle)
        }
    }

    /// Écrit le montage en GIF dans `out`. `stop` : abandonner (estimation dépassée). Renvoie la sortie et
    /// la première image (pour la miniature).
    pub(super) fn render<W: std::io::Write>(&self, edit: &Edit, out: W, stop: &dyn Fn() -> bool) -> Result<(W, image::RgbaImage), String> {
        let frames = edit.frames(&self.start, &self.delay);
        let (ow, oh) = edit.out_size(self.w as u32, self.h as u32);
        let mut gw = crate::gif::GifWriter::to(out, ow, oh)?;
        let mut st: Option<(usize, State)> = None;
        let mut first: Option<image::RgbaImage> = None;
        let mut last_t: Option<f64> = None;
        for f in &frames {
            if stop() {
                return Err("stopped".into());
            }
            // l'écran de l'image : à la suite de la précédente si possible, sinon recomposé
            let state = match st.take() {
                Some((k, mut s)) if k + 1 == f.src => {
                    self.step(&mut s, f.src);
                    s
                }
                Some((k, s)) if k == f.src => s,
                _ => self.state_at(f.src),
            };
            let t = f.at as f64 / 1000.0 / edit.speed as f64;
            // très accéléré : deux images à moins de 2 centièmes, la seconde est sautée (un GIF ne sait pas
            // aller plus vite)
            if last_t.is_none_or(|l| t - l >= 0.02) {
                let img = self.output(&state.canvas, edit, self.start[f.src]);
                if first.is_none() {
                    first = Some(img.clone());
                }
                gw.push(t, img.into_raw())?;
                last_t = Some(t);
            }
            st = Some((f.src, state));
        }
        let first = first.ok_or("no frame")?;
        let out = gw.finish(edit.len() as f64 / 1000.0 / edit.speed as f64)?;
        Ok((out, first))
    }
}

/// Compte les octets écrits : le poids du GIF sans l'écrire nulle part.
pub(super) struct Count(pub(super) u64);
impl std::io::Write for Count {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0 += b.len() as u64;
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

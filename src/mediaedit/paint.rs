//! Les annotations d'une vidéo, à l'écran : posées par-dessus l'image (l'export les dessine dedans, voir
//! `overlay.rs`, à partir des mêmes dessins). Chaque annotation est une petite texture, faite une fois ;
//! un flou est refait depuis les pixels de l'image chaque fois qu'elle change.
use super::*;
use crate::annot::{paint_op, Op};
use crate::overlay::{blur_box, Sprite};
use std::sync::Arc;

/// L'image de la vidéo affichée : ses pixels (pour le flou), et un numéro qui change avec elle.
#[derive(Default)]
pub(super) struct Pic {
    img: Option<Arc<egui::ColorImage>>,
    no: u64,
}

impl Pic {
    pub(super) fn set(&mut self, img: Arc<egui::ColorImage>) {
        self.img = Some(img);
        self.no += 1;
    }
}

/// Une annotation dessinée, et sa texture (rien si elle est hors de l'image).
struct Drawn {
    op: Op,
    sprite: Option<(Sprite, egui::TextureHandle)>,
    used: bool,
}

/// Un flou : l'image et tout ce qu'il y a jusqu'à lui (lui compris) quand il a été fait, et ses carrés.
struct Mosaic {
    of: (u64, Vec<(Op, u32)>),
    tex: egui::TextureHandle,
}

#[derive(Default)]
pub(super) struct Painted {
    drawn: Vec<Drawn>,
    mosaics: Vec<Mosaic>,
}

impl Painted {
    /// Le dessin de `op` (fait s'il manque). None : hors de l'image.
    fn sprite(&mut self, ctx: &egui::Context, op: &Op, size: (usize, usize)) -> Option<&(Sprite, egui::TextureHandle)> {
        let i = match self.drawn.iter().position(|d| d.op == *op) {
            Some(i) => i,
            None => {
                let sprite = Sprite::new(op, size).map(|s| {
                    let img = to_image(&s, ctx.input(|i| i.max_texture_side));
                    let tex = ctx.load_texture("video_note", img, egui::TextureOptions::LINEAR);
                    (s, tex)
                });
                self.drawn.push(Drawn { op: op.clone(), sprite, used: true });
                self.drawn.len() - 1
            }
        };
        self.drawn[i].used = true;
        self.drawn[i].sprite.as_ref()
    }

    fn known(&self, op: &Op) -> bool {
        self.drawn.iter().any(|d| d.op == *op)
    }

    /// Le `n`-ième flou à l'écran, `list[..]` étant tout ce qui est derrière lui, et lui en dernier.
    #[allow(clippy::too_many_arguments)]
    fn mosaic(&mut self, ctx: &egui::Context, n: usize, list: &[(Op, u32)], pic: &Pic, size: (usize, usize), zone: [usize; 4], bs: usize) -> Option<egui::TextureId> {
        let of = (pic.no, list.to_vec());
        if let Some(m) = self.mosaics.get(n).filter(|m| m.of == of) {
            return Some(m.tex.id());
        }
        let img = pic.img.as_ref()?;
        // la zone dans l'image affichée (une vidéo plus grande que l'écran y est réduite)
        let [pw, ph] = img.size;
        let k = (pw as f32 / size.0 as f32, ph as f32 / size.1 as f32);
        let map = |v: usize, k: f32, m: usize| ((v as f32 * k).round() as usize).min(m);
        let (x0, y0, x1, y1) = (map(zone[0], k.0, pw), map(zone[1], k.1, ph), map(zone[2], k.0, pw), map(zone[3], k.1, ph));
        let (w, h) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
        if w == 0 || h == 0 {
            return None;
        }
        let mut px: Vec<Color32> = Vec::with_capacity(w * h);
        for y in y0..y1 {
            px.extend_from_slice(&img.pixels[y * pw + x0..y * pw + x1]);
        }
        // ce qui est derrière lui est flouté avec l'image
        for (op, f) in &list[..list.len() - 1] {
            if let Some((b, bs)) = blur_box(op, size) {
                let r = [map(b[0], k.0, pw), map(b[1], k.1, ph), map(b[2], k.0, pw), map(b[3], k.1, ph)];
                let r = [r[0].max(x0) - x0, r[1].max(y0) - y0, r[2].clamp(x0, x1) - x0, r[3].clamp(y0, y1) - y0];
                average(&mut px, w, r, side(bs, k.0));
            } else if let Some((s, _)) = self.sprite(ctx, op, size) {
                for y in 0..h {
                    let sy = ((y + y0) as f32 + 0.5) / k.1;
                    let Some(sy) = (sy as usize).checked_sub(s.y).filter(|&v| v < s.h) else { continue };
                    for x in 0..w {
                        let sx = ((x + x0) as f32 + 0.5) / k.0;
                        let Some(sx) = (sx as usize).checked_sub(s.x).filter(|&v| v < s.w) else { continue };
                        let c = s.px[sy * s.w + sx];
                        if c[3] > 0 {
                            let d = &mut px[y * w + x];
                            *d = over(*d, c, *f);
                        }
                    }
                }
            }
        }
        // un point par carré, agrandi sans lissage
        let bs = side(bs, k.0);
        average(&mut px, w, [0, 0, w, h], bs);
        let small = egui::ColorImage { size: [w.div_ceil(bs), h.div_ceil(bs)], pixels: (0..h).step_by(bs).flat_map(|y| (0..w).step_by(bs).map(move |x| (x, y))).map(|(x, y)| px[y * w + x]).collect() };
        match self.mosaics.get_mut(n) {
            Some(m) => {
                m.tex.set(small, egui::TextureOptions::NEAREST);
                m.of = of;
            }
            None => {
                let tex = ctx.load_texture("video_blur", small, egui::TextureOptions::NEAREST);
                self.mosaics.push(Mosaic { of, tex });
            }
        }
        self.mosaics.get(n).map(|m| m.tex.id())
    }
}

/// La couleur `c` (déjà multipliée par son opacité) posée sur `d`, à l'opacité `f` (0 à 256).
fn over(d: Color32, c: [u8; 4], f: u32) -> Color32 {
    const ONE: u32 = 255 * 256;
    let left = ONE - c[3] as u32 * f;
    let mix = |d: u8, c: u8| ((d as u32 * left + c as u32 * f * 255 + ONE / 2) / ONE).min(255) as u8;
    Color32::from_rgb(mix(d.r(), c[0]), mix(d.g(), c[1]), mix(d.b(), c[2]))
}

/// Côté des carrés d'un flou dans l'image affichée.
fn side(bs: usize, k: f32) -> usize {
    ((bs as f32 * k).round() as usize).max(2)
}

/// Remplace chaque carré de `bs` pixels de la zone `[gauche, haut, droite, bas]` par sa moyenne.
fn average(px: &mut [Color32], stride: usize, [x0, y0, x1, y1]: [usize; 4], bs: usize) {
    for y in (y0..y1).step_by(bs) {
        for x in (x0..x1).step_by(bs) {
            let (xe, ye) = ((x + bs).min(x1), (y + bs).min(y1));
            let (mut r, mut g, mut b) = (0u32, 0u32, 0u32);
            for yy in y..ye {
                for c in &px[yy * stride + x..yy * stride + xe] {
                    r += c.r() as u32;
                    g += c.g() as u32;
                    b += c.b() as u32;
                }
            }
            let n = ((xe - x) * (ye - y)) as u32;
            let m = Color32::from_rgb((r / n) as u8, (g / n) as u8, (b / n) as u8);
            for yy in y..ye {
                px[yy * stride + x..yy * stride + xe].fill(m);
            }
        }
    }
}

/// La texture d'une annotation, réduite si la carte graphique ne prend pas d'aussi grandes textures.
fn to_image(s: &Sprite, max: usize) -> egui::ColorImage {
    let step = s.w.max(s.h).div_ceil(max.max(64)).max(1);
    let (w, h) = (s.w.div_ceil(step), s.h.div_ceil(step));
    let at = |x: usize, y: usize| {
        let [r, g, b, a] = s.px[y * step * s.w + x * step];
        Color32::from_rgba_premultiplied(r, g, b, a)
    };
    egui::ColorImage { size: [w, h], pixels: (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| at(x, y)).collect() }
}

impl MediaEdit {
    /// Vidéo : pose sur l'image les annotations visibles à la tête de lecture, du fond vers le dessus.
    /// `r` : où l'image est dessinée, `s` : son échelle, `off` : coin haut-gauche de la partie affichée
    /// (pixels de la source), `skip` : l'annotation qu'on est en train de modifier (dessinée à part).
    pub(super) fn paint_notes(&mut self, ui: &egui::Ui, an: &Media, r: Rect, s: f32, off: Pos2, skip: Option<usize>) {
        let t = an.start[self.cur.min(an.start.len() - 1)];
        let size = (an.w, an.h);
        // à l'arrêt dans le mode « Annoter », sans le fondu : on voit ce qu'on place, même tout au début
        // de son passage
        let still = self.annot && !self.playing;
        let mut list: Vec<(usize, &Note)> = self.edit.notes.iter().enumerate().filter(|(i, n)| Some(*i) != skip && n.from <= t && t < n.to).collect();
        list.sort_by_key(|(_, n)| std::cmp::Reverse(n.lane));
        let list: Vec<(Op, u32)> = list.into_iter().map(|(_, n)| (n.op.clone(), if still { 256 } else { (n.opacity(t, self.edit.speed) * 256.0).round() as u32 })).collect();
        let Some(live) = self.live.as_mut() else { return };
        let done = &mut live.painted;
        done.drawn.iter_mut().for_each(|d| d.used = false);
        let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        let o = r.min - off.to_vec2() * s; // à l'écran : o + q × s
        let place = |x: usize, y: usize, w: usize, h: usize| Rect::from_min_size(o + vec2(x as f32, y as f32) * s, vec2(w as f32, h as f32) * s);
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        let down = ui.input(|i| i.pointer.any_down());
        let mut blurs = 0;
        for (i, (op, f)) in list.iter().enumerate() {
            if let Some((b, bs)) = blur_box(op, size) {
                let (w, h) = (b[2] - b[0], b[3] - b[1]);
                let at = place(b[0], b[1], w, h);
                match done.mosaic(ui.ctx(), blurs, &list[..=i], &live.pic, size, b, bs) {
                    // les carrés du bord sont coupés, comme dans le fichier
                    Some(tex) => {
                        let cut = |v: usize| v as f32 / (v.div_ceil(bs) * bs) as f32;
                        p.image(tex, at, Rect::from_min_max(pos2(0.0, 0.0), pos2(cut(w), cut(h))), Color32::WHITE);
                    }
                    // pas encore d'image : rien ne doit se voir dessous
                    None => {
                        p.rect_filled(at, 0.0, Color32::from_gray(60));
                    }
                }
                blurs += 1;
            } else if down && !done.known(op) {
                // un curseur qu'on tire (épaisseur, taille) : l'aperçu rapide, le vrai dessin au lâcher
                paint_op(&p, op, o, s);
            } else if let Some((sp, tex)) = done.sprite(ui.ctx(), op, size) {
                p.image(tex.id(), place(sp.x, sp.y, sp.w, sp.h), whole, Color32::from_white_alpha((*f).min(255) as u8));
            }
        }
        // les dessins qui ne servent plus sont lâchés, sauf ceux des annotations du montage (ils resservent
        // à la prochaine lecture)
        let notes = &self.edit.notes;
        done.drawn.retain(|d| d.used || notes.iter().any(|n| n.op == d.op));
        done.mosaics.truncate(blurs);
    }
}

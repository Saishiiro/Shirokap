//! Les annotations sur les images d'une vidéo. Chacune est dessinée une seule fois (avec le même rendu que
//! sur une photo ou un GIF, `annot::apply`), puis posée sur chaque image où elle se voit : en couleurs
//! pour l'aperçu de l'éditeur, en NV12 pour l'export (ce que donnent les décodeurs et prennent les
//! encodeurs). Le flou dépend de l'image : il est refait à chaque fois.
use crate::annot::{self, Op};
use crate::montage::Note;
use eframe::egui::{pos2, vec2, Rect};
use image::{Rgba, RgbaImage};

/// Une annotation dessinée : sa place dans l'image (coin pair, pour les couleurs du NV12) et ses pixels,
/// couleurs déjà multipliées par l'opacité.
pub(crate) struct Sprite {
    pub(crate) x: usize,
    pub(crate) y: usize,
    pub(crate) w: usize,
    pub(crate) h: usize,
    pub(crate) px: Vec<[u8; 4]>,
}

impl Sprite {
    /// Dessine `op` pour une image de `w` × `h`. None si rien ne tombe dans l'image (ou pour un flou).
    pub(crate) fn new(op: &Op, (w, h): (usize, usize)) -> Option<Sprite> {
        if matches!(op, Op::Blur { .. } | Op::Erase { .. } | Op::Crop { .. }) {
            return None;
        }
        let [x0, y0, x1, y1] = even_box(reach(op), (w, h))?;
        let (w, h) = (x1 - x0, y1 - y0);
        // dessinée deux fois plus grande puis réduite : des bords lisses (en vidéo, les escaliers d'un trait
        // se voient) ; sauf une annotation immense, où ça coûterait trop de mémoire
        let k = if w * h <= 4_500_000 { 2usize } else { 1 };
        let mut ops = strokes(op);
        for op in &mut ops {
            annot::op_move(op, -vec2(x0 as f32, y0 as f32));
            scale_op(op, k as f32, k as f32);
        }
        // sur du noir et sur du blanc : l'écart entre les deux donne l'opacité, le noir les couleurs
        let none = RgbaImage::new(0, 0);
        let on = |c: u8| {
            let mut im = RgbaImage::from_pixel((w * k) as u32, (h * k) as u32, Rgba([c, c, c, 255]));
            ops.iter().for_each(|op| annot::apply(&mut im, &none, op));
            im.into_raw()
        };
        let (black, white) = (on(0), on(255));
        let n = (k * k) as u32;
        let px: Vec<[u8; 4]> = (0..w * h)
            .map(|i| {
                let (x, y) = (i % w * k, i / w * k);
                let (mut c, mut gap) = ([0u32; 3], 0u32);
                for j in 0..k * k {
                    let at = ((y + j / k) * w * k + x + j % k) * 4;
                    for q in 0..3 {
                        c[q] += black[at + q] as u32;
                        gap += white[at + q].saturating_sub(black[at + q]) as u32;
                    }
                }
                let a = 255 - ((gap + n * 3 / 2) / (n * 3)).min(255) as u8;
                let c = c.map(|v| (((v + n / 2) / n) as u8).min(a));
                [c[0], c[1], c[2], a]
            })
            .collect();
        Some(Sprite { x: x0, y: y0, w, h, px })
    }
}

/// Les traits d'une flèche un par un (la taille de sa pointe a un minimum en pixels de la vidéo, à garder
/// quand elle est dessinée plus grande) ; les autres annotations telles quelles.
fn strokes(op: &Op) -> Vec<Op> {
    use annot::ShapeKind::{Arrow, DoubleArrow, Line};
    match op {
        Op::Shape { kind: kind @ (Arrow | DoubleArrow), a, b, col, w } => {
            let line = |a, b| Op::Shape { kind: Line, a, b, col: *col, w: *w };
            let mut v = vec![line(*a, *b)];
            v.extend(annot::arrow_head(*a, *b, *w).map(|h| line(*b, h)));
            if *kind == DoubleArrow {
                v.extend(annot::arrow_head(*b, *a, *w).map(|h| line(*a, h)));
            }
            v
        }
        _ => vec![op.clone()],
    }
}

/// Tout ce que `op` peut toucher (pixels de l'image), un peu large.
fn reach(op: &Op) -> Rect {
    let r = annot::op_bounds(op).expand(3.0);
    match op {
        Op::Text { pos, text, size, .. } => {
            // l'ombre, les lettres qui débordent, et les caractères d'une autre police (plus larges)
            let n = text.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f32;
            let wide = if text.is_ascii() { r } else { r.union(Rect::from_min_size(*pos, vec2(n * size * 1.1, 1.0))) };
            wide.expand(size * 0.3)
        }
        _ => r,
    }
}

/// Un rectangle aux bords pairs, vers l'extérieur, dans l'image : gauche, haut, droite, bas.
fn even_box(r: Rect, (w, h): (usize, usize)) -> Option<[usize; 4]> {
    if !(r.min.x.is_finite() && r.min.y.is_finite() && r.max.x.is_finite() && r.max.y.is_finite()) {
        return None;
    }
    let lo = |v: f32| (v.max(0.0).floor() as usize) & !1;
    let hi = |v: f32, m: usize| ((v.max(0.0).ceil() as usize + 1) & !1).min(m);
    let b = [lo(r.min.x), lo(r.min.y), hi(r.max.x, w), hi(r.max.y, h)];
    (b[0] < b[2] && b[1] < b[3]).then_some(b)
}

/// La zone d'un flou (bords pairs), et le côté de ses carrés : 14 pixels en 1080p comme sur une photo,
/// plus dans une vidéo plus grande (en 4K, 14 pixels laissent lire un texte).
pub(crate) fn blur_box(op: &Op, size: (usize, usize)) -> Option<([usize; 4], usize)> {
    let Op::Blur { a, b } = op else { return None };
    let bs = 14.0 * (size.0.min(size.1) as f32 / 1080.0).max(1.0);
    Some((even_box(Rect::from_two_pos(*a, *b), size)?, (bs / 2.0).round() as usize * 2))
}

// ---------- export : NV12 ----------

/// Les couleurs de la vidéo : BT.601 ou BT.709, plage limitée (16 à 235) ou complète.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Colors {
    pub(crate) bt601: bool,
    pub(crate) full: bool,
}

/// Une suite d'octets d'un plan à couvrir : où (ligne, octet), combien, et où sont ses valeurs.
struct Span {
    row: u32,
    x: u32,
    len: u32,
    at: u32,
}

/// Un plan d'une annotation (luminance, ou couleurs entrelacées), seulement là où elle couvre : pour
/// chaque octet, l'opacité et la valeur (× 128) déjà multipliée par elle.
#[derive(Default)]
struct Ink {
    spans: Vec<Span>,
    a: Vec<u8>,
    c: Vec<u16>,
}

impl Ink {
    /// Ajoute un octet ; à la suite du précédent si possible.
    fn push(&mut self, row: usize, x: usize, a: u8, c: f32) {
        match self.spans.last_mut() {
            Some(s) if s.row == row as u32 && s.x + s.len == x as u32 => s.len += 1,
            _ => self.spans.push(Span { row: row as u32, x: x as u32, len: 1, at: self.a.len() as u32 }),
        }
        self.a.push(a);
        self.c.push((c * 128.0).round().clamp(0.0, 255.0 * 128.0) as u16);
    }

    /// Pose le plan sur `plane` (lignes de `stride` octets), à l'opacité `f` (0 à 256).
    fn blend(&self, plane: &mut [u8], stride: usize, f: u32) {
        const ONE: u32 = 255 * 256;
        for s in &self.spans {
            let (n, at) = (s.len as usize, s.at as usize);
            let from = s.row as usize * stride + s.x as usize;
            let Some(dst) = plane.get_mut(from..from + n) else { continue };
            for ((d, &a), &c) in dst.iter_mut().zip(&self.a[at..at + n]).zip(&self.c[at..at + n]) {
                *d = ((*d as u32 * (ONE - a as u32 * f) + (c as u32 * f * 255 / 128) + ONE / 2) / ONE).min(255) as u8;
            }
        }
    }
}

enum Draw {
    /// flou : la zone, et le côté des carrés
    Blur([usize; 4], usize),
    Ink(Ink, Ink),
}

/// Une annotation prête pour l'export.
pub(crate) struct Layer {
    note: Note,
    draw: Draw,
}

/// Prépare les annotations `notes` (en pixels de l'éditeur, `frame`) pour des images de `size` pixels :
/// de celle du fond à celle du dessus.
pub(crate) fn layers(notes: &[Note], frame: (u32, u32), size: (usize, usize), colors: Colors) -> Vec<Layer> {
    let mut sorted: Vec<&Note> = notes.iter().collect();
    sorted.sort_by_key(|n| std::cmp::Reverse(n.lane));
    // en principe la même taille
    let k = vec2(size.0 as f32 / frame.0.max(1) as f32, size.1 as f32 / frame.1.max(1) as f32);
    sorted
        .into_iter()
        .filter_map(|n| {
            let mut note = n.clone();
            if (k - vec2(1.0, 1.0)).length() > 1e-4 {
                scale_op(&mut note.op, k.x, k.y);
            }
            let draw = match blur_box(&note.op, size) {
                Some((b, bs)) => Draw::Blur(b, bs),
                None => {
                    let (y, uv) = to_nv12(&Sprite::new(&note.op, size)?, colors);
                    Draw::Ink(y, uv)
                }
            };
            Some(Layer { note, draw })
        })
        .collect()
}

/// Met une annotation à l'échelle d'une image d'une autre taille.
fn scale_op(op: &mut Op, kx: f32, ky: f32) {
    let k = (kx * ky).sqrt();
    match op {
        Op::Pen { pts, w, .. } | Op::Erase { pts, w } => {
            pts.iter_mut().for_each(|p| *p = pos2(p.x * kx, p.y * ky));
            *w *= k;
        }
        Op::Shape { a, b, w, .. } => {
            (*a, *b) = (pos2(a.x * kx, a.y * ky), pos2(b.x * kx, b.y * ky));
            *w *= k;
        }
        Op::Highlight { a, b, .. } | Op::Blur { a, b } | Op::Crop { a, b } => (*a, *b) = (pos2(a.x * kx, a.y * ky), pos2(b.x * kx, b.y * ky)),
        Op::Text { pos, size, .. } | Op::Step { pos, size, .. } => {
            *pos = pos2(pos.x * kx, pos.y * ky);
            *size *= k;
        }
    }
}

/// Les deux plans d'une annotation dessinée.
fn to_nv12(s: &Sprite, c: Colors) -> (Ink, Ink) {
    let (kr, kb) = if c.bt601 { (0.299f32, 0.114f32) } else { (0.2126, 0.0722) };
    let kg = 1.0 - kr - kb;
    let (y0, ys, cs) = if c.full { (0.0f32, 1.0f32, 1.0f32) } else { (16.0, 219.0 / 255.0, 224.0 / 255.0) };
    let luma = |r: f32, g: f32, b: f32| kr * r + kg * g + kb * b;
    let (mut yp, mut uvp) = (Ink::default(), Ink::default());
    for y in 0..s.h {
        for x in 0..s.w {
            let [r, g, b, a] = s.px[y * s.w + x];
            if a > 0 {
                yp.push(s.y + y, s.x + x, a, y0 * a as f32 / 255.0 + ys * luma(r as f32, g as f32, b as f32));
            }
        }
    }
    // une couleur pour quatre pixels : leur moyenne (les pixels hors du dessin comptent : transparents)
    for y in (0..s.h).step_by(2) {
        for x in (0..s.w).step_by(2) {
            let mut m = [0u32; 4];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                if x + dx < s.w && y + dy < s.h {
                    let p = s.px[(y + dy) * s.w + x + dx];
                    (0..4).for_each(|k| m[k] += p[k] as u32);
                }
            }
            let a = ((m[3] + 2) / 4) as u8;
            if a > 0 {
                let [r, g, b, af] = m.map(|v| v as f32 / 4.0);
                let l = luma(r, g, b);
                let half = 128.0 * af / 255.0;
                let (row, at) = ((s.y + y) / 2, s.x + x);
                uvp.push(row, at, a, half + cs * 0.5 * (b - l) / (1.0 - kb));
                uvp.push(row, at + 1, a, half + cs * 0.5 * (r - l) / (1.0 - kr));
            }
        }
    }
    (yp, uvp)
}

/// Les annotations visibles à l'instant `t` (ms de l'éditeur) : leur place dans `layers`.
pub(crate) fn visible(layers: &[Layer], t: u32) -> Vec<usize> {
    (0..layers.len()).filter(|&i| layers[i].note.from <= t && t < layers[i].note.to).collect()
}

/// Dessine les annotations visibles à l'instant `t` sur une image NV12 sans marge de `w` × `h`.
pub(crate) fn draw(layers: &[Layer], t: u32, speed: f32, frame: &mut [u8], (w, h): (usize, usize)) {
    let (luma, chroma) = frame.split_at_mut(w * h);
    for l in layers.iter().filter(|l| l.note.from <= t && t < l.note.to) {
        match &l.draw {
            Draw::Blur([x0, y0, x1, y1], bs) => {
                blocks(luma, w, [*x0, *y0, *x1, *y1], *bs, 1);
                // les couleurs : moitié moins de lignes, deux octets (U et V) pour deux pixels
                blocks(chroma, w, [*x0, *y0 / 2, *x1, y1.div_ceil(2)], *bs, 2);
            }
            Draw::Ink(y, uv) => {
                let f = (l.note.opacity(t, speed) * 256.0).round() as u32;
                if f > 0 {
                    y.blend(luma, w, f);
                    uv.blend(chroma, w, f);
                }
            }
        }
    }
}

/// Remplace la zone `[gauche, haut, droite, bas]` (octets, lignes) d'un plan par la moyenne de chaque
/// carré de `bs` octets de large. `step` : octets par valeur entrelacée (1 : luminance ; 2 : couleurs,
/// aux carrés deux fois moins hauts en lignes).
fn blocks(plane: &mut [u8], stride: usize, [x0, y0, x1, y1]: [usize; 4], bs: usize, step: usize) {
    let rows = plane.len() / stride.max(1);
    let (x1, y1) = (x1.min(stride), y1.min(rows));
    let bh = (bs / step).max(1);
    for y in (y0..y1).step_by(bh) {
        let ye = (y + bh).min(y1);
        for x in (x0..x1).step_by(bs) {
            let xe = (x + bs).min(x1);
            for c in 0..step {
                let (mut sum, mut n) = (0u32, 0u32);
                for yy in y..ye {
                    for v in plane[yy * stride + x..yy * stride + xe].iter().skip(c).step_by(step) {
                        sum += *v as u32;
                        n += 1;
                    }
                }
                let Some(m) = (sum + n / 2).checked_div(n) else { continue };
                for yy in y..ye {
                    for v in plane[yy * stride + x..yy * stride + xe].iter_mut().skip(c).step_by(step) {
                        *v = m as u8;
                    }
                }
            }
        }
    }
}

// ---------- une image gardée, ou un GIF tiré de la vidéo : en couleurs ----------

enum Paint {
    Blur([usize; 4], usize),
    Sprite(Sprite),
}

/// Une annotation prête à être posée sur une image en couleurs.
pub(crate) struct Stamp {
    note: Note,
    paint: Paint,
}

/// Comme `layers`, pour des images en couleurs de `size` pixels (plus petites que la vidéo pour un GIF).
pub(crate) fn stamps(notes: &[Note], frame: (u32, u32), size: (usize, usize)) -> Vec<Stamp> {
    let mut sorted: Vec<&Note> = notes.iter().collect();
    sorted.sort_by_key(|n| std::cmp::Reverse(n.lane));
    let k = vec2(size.0 as f32 / frame.0.max(1) as f32, size.1 as f32 / frame.1.max(1) as f32);
    sorted
        .into_iter()
        .filter_map(|n| {
            let paint = match blur_box(&n.op, (frame.0 as usize, frame.1 as usize)) {
                // les mêmes carrés que dans la vidéo, réduits avec elle
                Some((b, bs)) => {
                    let lo = |v: usize, k: f32| (v as f32 * k).floor() as usize;
                    let hi = |v: usize, k: f32, m: usize| ((v as f32 * k).ceil() as usize).min(m);
                    Paint::Blur([lo(b[0], k.x), lo(b[1], k.y), hi(b[2], k.x, size.0), hi(b[3], k.y, size.1)], ((bs as f32 * k.x).ceil() as usize).max(2))
                }
                None => {
                    let mut op = n.op.clone();
                    if (k - vec2(1.0, 1.0)).length() > 1e-4 {
                        scale_op(&mut op, k.x, k.y);
                    }
                    Paint::Sprite(Sprite::new(&op, size)?)
                }
            };
            Some(Stamp { note: n.clone(), paint })
        })
        .collect()
}

/// Pose les annotations visibles à l'instant `t` (ms de l'éditeur) sur l'image, de la taille donnée à
/// `stamps`.
pub(crate) fn stamp(stamps: &[Stamp], t: u32, speed: f32, img: &mut RgbaImage) {
    const ONE: u32 = 255 * 256;
    let (w, h) = (img.width() as usize, img.height() as usize);
    let px: &mut [u8] = img;
    for s in stamps.iter().filter(|s| s.note.from <= t && t < s.note.to) {
        match &s.paint {
            // quatre octets par pixel : les carrés font quatre fois plus d'octets de large que de lignes
            Paint::Blur([x0, y0, x1, y1], bs) => blocks(px, w * 4, [x0 * 4, *y0, x1 * 4, *y1], bs * 4, 4),
            Paint::Sprite(sp) => {
                let f = (s.note.opacity(t, speed) * 256.0).round() as u32;
                for y in 0..sp.h.min(h.saturating_sub(sp.y)) {
                    let row = &mut px[((sp.y + y) * w + sp.x) * 4..((sp.y + y + 1) * w) * 4];
                    for (d, c) in row.chunks_exact_mut(4).zip(&sp.px[y * sp.w..(y + 1) * sp.w]) {
                        if c[3] > 0 {
                            for q in 0..3 {
                                d[q] = ((d[q] as u32 * (ONE - c[3] as u32 * f) + c[q] as u32 * f * 255 + ONE / 2) / ONE).min(255) as u8;
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annot::ShapeKind;

    const TV: Colors = Colors { bt601: false, full: false };

    fn note(op: Op) -> Note {
        Note { op, from: 100, to: 1100, lane: 0, fade: false }
    }

    fn gray(w: usize, h: usize) -> Vec<u8> {
        let mut f = vec![90u8; w * h];
        f.resize(w * h * 3 / 2, 128);
        f
    }

    #[test]
    fn opaque_and_empty_pixels() {
        let s = Sprite::new(&Op::Shape { kind: ShapeKind::RectFill, a: pos2(10.0, 11.0), b: pos2(20.0, 21.0), col: [200, 10, 30], w: 1.0 }, (64, 64)).unwrap();
        let at = |x: usize, y: usize| s.px[(y - s.y) * s.w + x - s.x];
        assert_eq!(at(15, 15), [200, 10, 30, 255]);
        assert_eq!(at(8, 15), [0, 0, 0, 0]);
        assert_eq!((s.x % 2, s.y % 2), (0, 0));
        // surligneur : 40 % de la couleur
        let s = Sprite::new(&Op::Highlight { a: pos2(10.0, 10.0), b: pos2(20.0, 20.0), col: [250, 250, 0] }, (64, 64)).unwrap();
        let p = s.px[(15 - s.y) * s.w + 15 - s.x];
        assert!((p[3] as i32 - 102).abs() <= 1 && (p[0] as i32 - 100).abs() <= 1 && p[2] == 0, "{p:?}");
    }

    #[test]
    fn nothing_outside_the_picture() {
        let off = Op::Shape { kind: ShapeKind::RectFill, a: pos2(-50.0, -50.0), b: pos2(-10.0, -10.0), col: [255; 3], w: 1.0 };
        assert!(Sprite::new(&off, (64, 64)).is_none());
        // à cheval sur le bord : rien ne déborde sur la ligne d'à côté
        let l = layers(&[note(Op::Shape { kind: ShapeKind::RectFill, a: pos2(50.0, 10.0), b: pos2(90.0, 20.0), col: [255; 3], w: 1.0 })], (64, 64), (64, 64), TV);
        let mut f = gray(64, 64);
        draw(&l, 500, 1.0, &mut f, (64, 64));
        assert!(f[15 * 64..15 * 64 + 48].iter().all(|&v| v == 90) && f[15 * 64 + 60] == 235 && f[25 * 64 + 60] == 90);
    }

    #[test]
    fn right_colors_in_the_file() {
        // rouge pur : les valeurs connues du BT.709 et du BT.601, plage limitée
        for (c, want) in [(TV, [63u8, 102, 240]), (Colors { bt601: true, full: false }, [81, 90, 240]), (Colors { bt601: true, full: true }, [76, 85, 255])] {
            let l = layers(&[note(Op::Shape { kind: ShapeKind::RectFill, a: pos2(8.0, 8.0), b: pos2(40.0, 40.0), col: [255, 0, 0], w: 1.0 })], (64, 64), (64, 64), c);
            let mut f = gray(64, 64);
            draw(&l, 500, 1.0, &mut f, (64, 64));
            let got = [f[20 * 64 + 20], f[64 * 64 + 10 * 64 + 20], f[64 * 64 + 10 * 64 + 21]];
            assert!(got.iter().zip(want).all(|(g, w)| (*g as i32 - w as i32).abs() <= 1), "{c:?}: {got:?}, expected {want:?}");
            // à côté, rien ne change ; avant et après son passage non plus
            assert_eq!((f[50 * 64 + 50], f[64 * 64 + 25 * 64 + 50]), (90, 128));
            let mut f = gray(64, 64);
            draw(&l, 99, 1.0, &mut f, (64, 64));
            draw(&l, 1100, 1.0, &mut f, (64, 64));
            assert_eq!(f, gray(64, 64));
        }
    }

    #[test]
    fn fades_in_and_out() {
        let mut n = note(Op::Shape { kind: ShapeKind::RectFill, a: pos2(8.0, 8.0), b: pos2(40.0, 40.0), col: [255; 3], w: 1.0 });
        n.fade = true;
        let l = layers(&[n], (64, 64), (64, 64), TV);
        let at = |t: u32| {
            let mut f = gray(64, 64);
            draw(&l, t, 1.0, &mut f, (64, 64));
            f[20 * 64 + 20]
        };
        assert!(at(100) < 95 && (at(225) as i32 - 162).abs() < 6 && at(600) == 235 && (at(975) as i32 - 162).abs() < 6 && at(1099) < 95);
    }

    #[test]
    fn blur_hides_the_detail_and_what_is_behind() {
        let (w, h) = (128, 128);
        let mut f = gray(w, h);
        for y in 0..h {
            for x in 0..w {
                f[y * w + x] = if (x / 3 + y / 3) % 2 == 0 { 30 } else { 220 };
            }
        }
        let before = f.clone();
        // un trait derrière le flou : flouté aussi
        let mut line = note(Op::Shape { kind: ShapeKind::Line, a: pos2(0.0, 64.0), b: pos2(127.0, 64.0), col: [255; 3], w: 3.0 });
        line.lane = 1;
        let l = layers(&[note(Op::Blur { a: pos2(31.0, 33.0), b: pos2(90.0, 91.0) }), line], (128, 128), (w, h), TV);
        draw(&l, 500, 1.0, &mut f, (w, h));
        // la zone, aux bords pairs vers l'extérieur ; carrés de 14 : chacun d'une seule valeur
        for y in 32..92 {
            for x in 30..90 {
                let (bx, by) = (30 + (x - 30) / 14 * 14, 32 + (y - 32) / 14 * 14);
                assert_eq!(f[y * w + x], f[by * w + bx], "{x},{y}");
            }
        }
        assert!(f[40 * w + 40] > 80 && f[40 * w + 40] < 170);
        // autour, l'image d'origine
        assert_eq!(f[20 * w + 20], before[20 * w + 20]);
        assert_eq!(f[64 * w + 10], 235);
    }

    #[test]
    fn bigger_blocks_in_4k() {
        let b = |w, h| blur_box(&Op::Blur { a: pos2(0.0, 0.0), b: pos2(50.0, 50.0) }, (w, h)).unwrap().1;
        assert_eq!((b(1280, 720), b(1920, 1080), b(3840, 2160), b(1080, 1920)), (14, 14, 28, 14));
    }
}

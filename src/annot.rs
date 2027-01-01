//! Annotations partagées par l'éditeur d'annotations (photos) et l'éditeur de GIF : ce qu'on dessine
//! (`Op`), son rendu sur les pixels (le même pour l'aperçu exact et le fichier enregistré), son aperçu
//! rapide à l'écran et les boutons d'outils.

use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke};
use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};
use image::RgbaImage;
use crate::i18n::cjk_font;
use crate::picker::on_accent;

pub(crate) static FONT: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.ttf");

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum ShapeKind {
    Rect,
    RectFill,
    Ellipse,
    EllipseFill,
    Line,
    Arrow,
    DoubleArrow,
}

pub(crate) const SHAPES: [(ShapeKind, &str); 7] = [
    (ShapeKind::Rect, "Rectangle"),
    (ShapeKind::RectFill, "Rectangle plein"),
    (ShapeKind::Ellipse, "Ellipse"),
    (ShapeKind::EllipseFill, "Ellipse pleine"),
    (ShapeKind::Line, "Ligne"),
    (ShapeKind::Arrow, "Flèche"),
    (ShapeKind::DoubleArrow, "Flèche double"),
];

#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Op {
    Pen { pts: Vec<Pos2>, col: [u8; 3], w: f32 },
    Shape { kind: ShapeKind, a: Pos2, b: Pos2, col: [u8; 3], w: f32 },
    Highlight { a: Pos2, b: Pos2, col: [u8; 3] },
    Blur { a: Pos2, b: Pos2 },
    Text { pos: Pos2, text: String, col: [u8; 3], size: f32 },
    Step { pos: Pos2, n: u32, col: [u8; 3], size: f32 },
    Erase { pts: Vec<Pos2>, w: f32 }, // gomme : restaure les pixels d'origine
    Crop { a: Pos2, b: Pos2 },        // rognage : ne garde que ce rectangle (coordonnées de l'image à ce moment-là)
}

pub(crate) fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

pub(crate) fn contrast(c: [u8; 3]) -> [u8; 3] {
    let lum = 0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32;
    if lum > 160.0 {
        [0, 0, 0]
    } else {
        [255, 255, 255]
    }
}

pub(crate) fn arrow_head(a: Pos2, b: Pos2, w: f32) -> [Pos2; 2] {
    let ang = (b.y - a.y).atan2(b.x - a.x);
    let len = (w * 4.0).max(18.0);
    [ang + 2.6, ang - 2.6].map(|t| pos2(b.x + len * t.cos(), b.y + len * t.sin()))
}

// ---------- rendu sur les pixels ----------
pub(crate) fn blend(img: &mut RgbaImage, x: i32, y: i32, c: [u8; 3], a: f32) {
    if x < 0 || y < 0 || x >= img.width() as i32 || y >= img.height() as i32 {
        return;
    }
    let p = img.get_pixel_mut(x as u32, y as u32);
    for (d, &s) in p.0.iter_mut().zip(c.iter()) {
        *d = (*d as f32 * (1.0 - a) + s as f32 * a) as u8;
    }
}

pub(crate) fn disc(img: &mut RgbaImage, cx: f32, cy: f32, r: f32, c: [u8; 3]) {
    for y in (cy - r).floor() as i32..=(cy + r).ceil() as i32 {
        for x in (cx - r).floor() as i32..=(cx + r).ceil() as i32 {
            let (dx, dy) = (x as f32 - cx, y as f32 - cy);
            if dx * dx + dy * dy <= r * r {
                blend(img, x, y, c, 1.0);
            }
        }
    }
}

pub(crate) fn line(img: &mut RgbaImage, a: Pos2, b: Pos2, w: f32, c: [u8; 3]) {
    let r = (w / 2.0).max(0.5);
    let n = a.distance(b).ceil().max(1.0) as i32;
    for i in 0..=n {
        let t = i as f32 / n as f32;
        disc(img, a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, r, c);
    }
}

/// Gomme : remet les pixels de l'image d'origine dans un disque.
pub(crate) fn erase_disc(img: &mut RgbaImage, orig: &RgbaImage, cx: f32, cy: f32, r: f32) {
    let (w, h) = (img.width() as i32, img.height() as i32);
    let x0 = ((cx - r).floor() as i32).max(0);
    let x1 = ((cx + r).ceil() as i32).min(w - 1);
    let y0 = ((cy - r).floor() as i32).max(0);
    let y1 = ((cy + r).ceil() as i32).min(h - 1);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let (dx, dy) = (x as f32 - cx, y as f32 - cy);
            if dx * dx + dy * dy <= r * r {
                let px = *orig.get_pixel(x as u32, y as u32);
                img.put_pixel(x as u32, y as u32, px);
            }
        }
    }
}

pub(crate) fn erase_line(img: &mut RgbaImage, orig: &RgbaImage, a: Pos2, b: Pos2, w: f32) {
    let r = (w / 2.0).max(0.5);
    let n = a.distance(b).ceil().max(1.0) as i32;
    for i in 0..=n {
        let t = i as f32 / n as f32;
        erase_disc(img, orig, a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, r);
    }
}

pub(crate) fn bounds(img: &RgbaImage, a: Pos2, b: Pos2) -> (u32, u32, u32, u32) {
    let x0 = a.x.min(b.x).max(0.0) as u32;
    let y0 = a.y.min(b.y).max(0.0) as u32;
    let x1 = (a.x.max(b.x).max(0.0) as u32).min(img.width());
    let y1 = (a.y.max(b.y).max(0.0) as u32).min(img.height());
    (x0, y0, x1, y1)
}

pub(crate) fn fill(img: &mut RgbaImage, a: Pos2, b: Pos2, c: [u8; 3], alpha: f32) {
    let (x0, y0, x1, y1) = bounds(img, a, b);
    for y in y0..y1 {
        for x in x0..x1 {
            blend(img, x as i32, y as i32, c, alpha);
        }
    }
}

pub(crate) fn ellipse_pts(a: Pos2, b: Pos2) -> Vec<Pos2> {
    let c = pos2((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    let (rx, ry) = ((b.x - a.x).abs() / 2.0, (b.y - a.y).abs() / 2.0);
    let n = ((rx + ry) * 0.9).clamp(24.0, 400.0) as usize;
    (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32 * std::f32::consts::TAU;
            pos2(c.x + rx * t.cos(), c.y + ry * t.sin())
        })
        .collect()
}

pub(crate) fn fill_ellipse(img: &mut RgbaImage, a: Pos2, b: Pos2, c: [u8; 3]) {
    let (x0, y0, x1, y1) = bounds(img, a, b);
    let (cx, cy) = ((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    let rx = ((b.x - a.x).abs() / 2.0).max(0.5);
    let ry = ((b.y - a.y).abs() / 2.0).max(0.5);
    for y in y0..y1 {
        for x in x0..x1 {
            let (dx, dy) = ((x as f32 + 0.5 - cx) / rx, (y as f32 + 0.5 - cy) / ry);
            if dx * dx + dy * dy <= 1.0 {
                blend(img, x as i32, y as i32, c, 1.0);
            }
        }
    }
}

pub(crate) fn pixelate(img: &mut RgbaImage, a: Pos2, b: Pos2) {
    let (x0, y0, x1, y1) = bounds(img, a, b);
    let bs = 14u32;
    let mut y = y0;
    while y < y1 {
        let ye = (y + bs).min(y1);
        let mut x = x0;
        while x < x1 {
            let xe = (x + bs).min(x1);
            let (mut r, mut g, mut bl, mut n) = (0u32, 0u32, 0u32, 0u32);
            for yy in y..ye {
                for xx in x..xe {
                    let p = img.get_pixel(xx, yy).0;
                    r += p[0] as u32;
                    g += p[1] as u32;
                    bl += p[2] as u32;
                    n += 1;
                }
            }
            if let (Some(r), Some(g), Some(bl)) = (r.checked_div(n), g.checked_div(n), bl.checked_div(n)) {
                let avg = [r as u8, g as u8, bl as u8];
                for yy in y..ye {
                    for xx in x..xe {
                        img.get_pixel_mut(xx, yy).0[..3].copy_from_slice(&avg);
                    }
                }
            }
            x += bs;
        }
        y += bs;
    }
}

// ---------- texte (police intégrée à egui, rasterisée avec ab_glyph) ----------

/// Une taille d'annotation est en points (à 96 par pouce, comme `px` la convertit) ; egui compte en pixels.
pub(crate) const PT: f32 = 96.0 / 72.0;

/// La police (Inter SemiBold) et la taille à l'écran d'un texte de taille `size` : les mêmes que dans l'image
/// finale (sans la conversion, un texte qu'on tape ou qu'on déplace était un quart plus petit).
pub(crate) fn bf(size: f32) -> FontId {
    FontId::new(size * PT, egui::FontFamily::Name("bold".into()))
}

/// Échelle de la police pour une taille de `em` points (`PT` pixels chacun), et non la hauteur totale
/// ascendante + descendante.
pub(crate) fn px(font: &FontRef, em: f32) -> PxScale {
    font.pt_to_px_scale(em).unwrap_or(PxScale::from(em * PT * 1.21))
}

pub(crate) fn text_w(font: &FontRef, size: f32, s: &str) -> f32 {
    let sf = font.as_scaled(px(font, size));
    s.chars().map(|c| sf.h_advance(font.glyph_id(c))).sum()
}

/// Polices de l'image finale : Inter, plus la police chinoise de Windows si le texte contient
/// des caractères absents d'Inter (chinois, japonais…).
pub(crate) fn fonts_for(text: &str) -> Vec<FontRef<'static>> {
    let mut v: Vec<FontRef<'static>> = FontRef::try_from_slice(FONT).ok().into_iter().collect();
    let missing = v.first().map(|f| text.chars().any(|c| !c.is_whitespace() && f.glyph_id(c).0 == 0)).unwrap_or(false);
    if missing {
        if let Some(b) = cjk_font() {
            if let Ok(f) = FontRef::try_from_slice_and_index(b, 0) {
                v.push(f);
            }
        }
    }
    v
}

/// `pos` = coin haut-gauche du texte. `bold` = épaisseur simulée en pixels.
/// Chaque caractère utilise la première police qui le contient.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_text(img: &mut RgbaImage, fonts: &[FontRef], pos: Pos2, text: &str, size: f32, col: [u8; 3], alpha: f32, bold: i32) {
    let Some(main) = fonts.first() else { return };
    let sf = main.as_scaled(px(main, size));
    let lh = sf.ascent() - sf.descent() + sf.line_gap();
    for (li, ln) in text.lines().enumerate() {
        let mut x = pos.x;
        let y = pos.y + sf.ascent() + li as f32 * lh;
        let mut prev: Option<(usize, ab_glyph::GlyphId)> = None;
        for ch in ln.chars() {
            let fi = fonts.iter().position(|f| f.glyph_id(ch).0 != 0).unwrap_or(0);
            let font = &fonts[fi];
            let scale = px(font, size);
            let fs = font.as_scaled(scale);
            let id = font.glyph_id(ch);
            if let Some((pf, p)) = prev {
                if pf == fi {
                    x += fs.kern(p, id);
                }
            }
            let g = id.with_scale_and_position(scale, point(x, y));
            x += fs.h_advance(id);
            prev = Some((fi, id));
            if let Some(o) = font.outline_glyph(g) {
                let b = o.px_bounds();
                o.draw(|gx, gy, cov| {
                    let (px, py) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                    for d in 0..=bold {
                        blend(img, px + d, py, col, cov * alpha);
                    }
                });
            }
        }
    }
}

/// Rectangle entier de `a`-`b` dans l'image (au moins 1 × 1 pixel).
pub(crate) fn crop_box(img: &RgbaImage, a: Pos2, b: Pos2) -> (u32, u32, u32, u32) {
    let (x0, y0, x1, y1) = bounds(img, a, b);
    let x0 = x0.min(img.width().saturating_sub(1));
    let y0 = y0.min(img.height().saturating_sub(1));
    (x0, y0, x1.max(x0 + 1).min(img.width()) - x0, y1.max(y0 + 1).min(img.height()) - y0)
}

pub(crate) fn apply(img: &mut RgbaImage, orig: &RgbaImage, op: &Op) {
    match op {
        Op::Crop { .. } => {} // voir apply_both
        Op::Erase { pts, w } => {
            if pts.len() == 1 {
                erase_disc(img, orig, pts[0].x, pts[0].y, (*w / 2.0).max(0.5));
            }
            for s in pts.windows(2) {
                erase_line(img, orig, s[0], s[1], *w);
            }
        }
        Op::Pen { pts, col, w } => {
            if pts.len() == 1 {
                disc(img, pts[0].x, pts[0].y, (*w / 2.0).max(0.5), *col);
            }
            for s in pts.windows(2) {
                line(img, s[0], s[1], *w, *col);
            }
        }
        Op::Shape { kind, a, b, col, w } => match kind {
            ShapeKind::Rect => {
                let (lo, hi) = (a.min(*b), a.max(*b));
                let c = [lo, pos2(hi.x, lo.y), hi, pos2(lo.x, hi.y), lo];
                for s in c.windows(2) {
                    line(img, s[0], s[1], *w, *col);
                }
            }
            ShapeKind::RectFill => fill(img, *a, *b, *col, 1.0),
            ShapeKind::Ellipse => {
                let pts = ellipse_pts(*a, *b);
                for s in pts.windows(2) {
                    line(img, s[0], s[1], *w, *col);
                }
            }
            ShapeKind::EllipseFill => fill_ellipse(img, *a, *b, *col),
            ShapeKind::Line => line(img, *a, *b, *w, *col),
            ShapeKind::Arrow | ShapeKind::DoubleArrow => {
                line(img, *a, *b, *w, *col);
                for h in arrow_head(*a, *b, *w) {
                    line(img, *b, h, *w, *col);
                }
                if *kind == ShapeKind::DoubleArrow {
                    for h in arrow_head(*b, *a, *w) {
                        line(img, *a, h, *w, *col);
                    }
                }
            }
        },
        Op::Highlight { a, b, col } => fill(img, *a, *b, *col, 0.4),
        Op::Blur { a, b } => pixelate(img, *a, *b),
        Op::Text { pos, text, col, size } => {
            let fonts = fonts_for(text);
            let sh = (*size / 16.0).round().max(1.0);
            draw_text(img, &fonts, pos2(pos.x + sh, pos.y + sh), text, *size, [0, 0, 0], 0.55, 0); // ombre
            draw_text(img, &fonts, *pos, text, *size, *col, 1.0, 0);
        }
        Op::Step { pos, n, col, size } => {
            disc(img, pos.x, pos.y, *size * 0.7, *col);
            let fonts = fonts_for("");
            if let Some(f) = fonts.first() {
                let s = n.to_string();
                let sf = f.as_scaled(px(f, *size));
                let w = text_w(f, *size, &s);
                let top = pos.y - (sf.ascent() - sf.descent()) / 2.0;
                draw_text(img, &fonts, pos2(pos.x - w / 2.0, top), &s, *size, contrast(*col), 1.0, 0);
            }
        }
    }
}

// ---------- aperçu à l'écran ----------
pub(crate) fn paint_op(p: &egui::Painter, op: &Op, o: Pos2, s: f32) {
    let sp = |q: Pos2| o + q.to_vec2() * s;
    match op {
        Op::Erase { .. } | Op::Crop { .. } => {}
        Op::Pen { pts, col, w } => {
            let st = Stroke::new(*w * s, rgb(*col));
            for q in pts {
                p.circle_filled(sp(*q), *w * s / 2.0, rgb(*col));
            }
            for seg in pts.windows(2) {
                p.line_segment([sp(seg[0]), sp(seg[1])], st);
            }
        }
        Op::Shape { kind, a, b, col, w } => {
            let st = Stroke::new(*w * s, rgb(*col));
            let (lo, hi) = (sp(a.min(*b)), sp(a.max(*b)));
            match kind {
                ShapeKind::Rect => {
                    p.rect_stroke(Rect::from_min_max(lo, hi), 0.0, st);
                }
                ShapeKind::RectFill => {
                    p.rect_filled(Rect::from_min_max(lo, hi), 0.0, rgb(*col));
                }
                ShapeKind::Ellipse => {
                    p.add(egui::Shape::ellipse_stroke(lo + (hi - lo) / 2.0, (hi - lo) / 2.0, st));
                }
                ShapeKind::EllipseFill => {
                    p.add(egui::Shape::ellipse_filled(lo + (hi - lo) / 2.0, (hi - lo) / 2.0, rgb(*col)));
                }
                ShapeKind::Line => {
                    p.line_segment([sp(*a), sp(*b)], st);
                }
                ShapeKind::Arrow | ShapeKind::DoubleArrow => {
                    p.line_segment([sp(*a), sp(*b)], st);
                    for h in arrow_head(*a, *b, *w) {
                        p.line_segment([sp(*b), sp(h)], st);
                    }
                    if *kind == ShapeKind::DoubleArrow {
                        for h in arrow_head(*b, *a, *w) {
                            p.line_segment([sp(*a), sp(h)], st);
                        }
                    }
                }
            }
        }
        Op::Highlight { a, b, col } => {
            let c = Color32::from_rgba_unmultiplied(col[0], col[1], col[2], 100);
            p.rect_filled(Rect::from_min_max(sp(a.min(*b)), sp(a.max(*b))), 0.0, c);
        }
        Op::Blur { a, b } => {
            let r = Rect::from_min_max(sp(a.min(*b)), sp(a.max(*b)));
            p.rect_filled(r, 0.0, Color32::from_black_alpha(120));
            p.rect_stroke(r, 0.0, Stroke::new(1.0_f32, Color32::WHITE));
        }
        Op::Text { pos, text, col, size } => {
            let sh = (*size / 16.0).round().max(1.0); // la même ombre que dans l'image finale
            p.text(sp(*pos + vec2(sh, sh)), Align2::LEFT_TOP, text, bf(*size * s), Color32::from_black_alpha(140));
            p.text(sp(*pos), Align2::LEFT_TOP, text, bf(*size * s), rgb(*col));
        }
        Op::Step { pos, n, col, size } => {
            p.circle_filled(sp(*pos), *size * 0.7 * s, rgb(*col));
            p.text(sp(*pos), Align2::CENTER_CENTER, n.to_string(), bf(*size * s), rgb(contrast(*col)));
        }
    }
}

/// Barre de saisie clignotante (noir + blanc pour rester visible sur tous les fonds).
pub(crate) fn caret(p: &egui::Painter, x: f32, y: f32, h: f32) {
    p.line_segment([pos2(x, y), pos2(x, y + h)], Stroke::new(3.5_f32, Color32::from_black_alpha(170)));
    p.line_segment([pos2(x, y), pos2(x, y + h)], Stroke::new(1.6_f32, Color32::WHITE));
}

/// Bouton d'outil de l'éditeur : transparent, teinté au survol, plein de la couleur d'accent quand l'outil
/// est choisi. `chevron` : petite flèche (l'outil ouvre une liste). `label` vide : l'icône seule.
pub(crate) fn tool_btn(ui: &mut egui::Ui, selected: bool, icon: &str, label: &str, chevron: bool) -> egui::Response {
    tool_btn_shape(ui, selected, icon, label, chevron, None)
}

/// Hauteur d'un outil, et de la pilule qui les regroupe (4 px de marge en haut et en bas).
pub(crate) const TOOL_H: f32 = 34.0;
pub(crate) const TOOLS_H: f32 = TOOL_H + 8.0;
/// Place de la flèche d'un outil qui ouvre une liste.
const ARROW_W: f32 = 18.0;

/// Le texte d'un outil ; sans nom, l'icône seule (barre plus compacte, le nom en info-bulle).
fn tool_text(ui: &egui::Ui, icon: &str, label: &str) -> std::sync::Arc<egui::Galley> {
    let text = if label.is_empty() { icon.to_string() } else { format!("{icon}  {label}") };
    ui.painter().layout_no_wrap(text, FontId::proportional(14.5), Color32::PLACEHOLDER)
}

/// Largeur d'une pilule d'outils (ses marges comprises), avec ou sans leurs noms ; le troisième champ
/// de chaque outil : il ouvre une liste.
pub(crate) fn tools_width(ui: &egui::Ui, tools: &[(&str, &str, bool)], names: bool) -> f32 {
    let w = |t: &(&str, &str, bool)| tool_text(ui, t.0, if names { t.1 } else { "" }).size().x + 26.0 + if t.2 { ARROW_W } else { 0.0 };
    tools.iter().map(w).sum::<f32>() + 2.0 * tools.len().saturating_sub(1) as f32 + 8.0
}

/// Comme `tool_btn`, avec le dessin d'une forme à la place de l'icône : le bouton « Formes » montre la
/// forme choisie sans changer de largeur (son nom poussait les autres outils).
pub(crate) fn tool_btn_shape(ui: &mut egui::Ui, selected: bool, icon: &str, label: &str, chevron: bool, shape: Option<ShapeKind>) -> egui::Response {
    let g = tool_text(ui, icon, label);
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 26.0 + if chevron { ARROW_W } else { 0.0 }, TOOL_H), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let hk = ui.ctx().animate_bool_with_time(resp.id.with("hov"), resp.hovered(), crate::motion::t(0.2));
    let sk = ui.ctx().animate_bool_with_time(resp.id.with("sel"), selected, crate::motion::t(0.2));
    let v = ui.visuals();
    let acc = crate::gallery::ui_kit::accent_of(v);
    let p = ui.painter();
    if hk * (1.0 - sk) > 0.01 {
        p.rect_filled(rect, 17.0, v.widgets.hovered.weak_bg_fill.gamma_multiply(hk * (1.0 - sk)));
    }
    if sk > 0.01 {
        p.rect_filled(rect, 17.0, acc.gamma_multiply(sk));
    }
    let col = v.text_color().lerp_to_gamma(on_accent(acc), sk);
    let at = pos2(rect.min.x + 13.0, rect.center().y - g.size().y / 2.0);
    match shape {
        // la place de l'icône et son espace restent les mêmes : seul le nom est réécrit à sa position
        Some(k) => {
            let name = p.layout_no_wrap(label.to_string(), FontId::proportional(14.5), Color32::PLACEHOLDER);
            let x = at.x + g.size().x - name.size().x;
            shape_glyph(p, Rect::from_center_size(pos2(at.x + 7.5, rect.center().y), vec2(15.0, 11.0)), k, col);
            p.galley(pos2(x, at.y), name, col);
        }
        None => {
            p.galley(at, g, col);
        }
    }
    if chevron {
        let c = pos2(rect.right() - 16.0, rect.center().y + 1.0);
        let st = Stroke::new(1.7_f32, col);
        p.line_segment([c + vec2(-4.0, -2.0), c + vec2(0.0, 2.0)], st);
        p.line_segment([c + vec2(0.0, 2.0), c + vec2(4.0, -2.0)], st);
    }
    resp
}

/// Petit dessin d'une forme (vignette du menu « Formes »), dans `r`.
pub(crate) fn shape_glyph(p: &egui::Painter, r: Rect, kind: ShapeKind, color: Color32) {
    let st = Stroke::new(1.8_f32, color);
    let (a, b) = (r.left_bottom(), r.right_top());
    // pointe de flèche en `to`, venant de `from`
    let head = |from: Pos2, to: Pos2| {
        let d = (to - from).normalized();
        let n = vec2(-d.y, d.x);
        p.line_segment([to, to - d * 6.0 + n * 4.0], st);
        p.line_segment([to, to - d * 6.0 - n * 4.0], st);
    };
    match kind {
        ShapeKind::Rect => {
            p.rect_stroke(r, 2.5, st);
        }
        ShapeKind::RectFill => {
            p.rect_filled(r, 2.5, color);
        }
        ShapeKind::Ellipse => {
            p.add(egui::Shape::ellipse_stroke(r.center(), r.size() / 2.0, st));
        }
        ShapeKind::EllipseFill => {
            p.add(egui::Shape::ellipse_filled(r.center(), r.size() / 2.0, color));
        }
        ShapeKind::Line => {
            p.line_segment([a, b], st);
        }
        ShapeKind::Arrow => {
            p.line_segment([a, b], st);
            head(a, b);
        }
        ShapeKind::DoubleArrow => {
            p.line_segment([a, b], st);
            head(a, b);
            head(b, a);
        }
    }
}

/// Ligne du menu « Formes » : vignette de la forme, son nom, une coche si elle est choisie.
pub(crate) fn shape_row(ui: &mut egui::Ui, w: f32, selected: bool, kind: ShapeKind, label: &str) -> egui::Response {
    // toute la largeur du menu (qui peut être plus large que `w`, par exemple sous un bouton plus long)
    let (rect, resp) = ui.allocate_at_least(vec2(w, 34.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let hk = ui.ctx().animate_bool_with_time(resp.id.with("hov"), resp.hovered(), crate::motion::t(0.15));
    let v = ui.visuals();
    let p = ui.painter();
    let fg = if selected { v.selection.stroke.color } else { v.text_color() };
    if selected {
        p.rect_filled(rect, 9.0, v.selection.bg_fill);
    } else if hk > 0.01 {
        p.rect_filled(rect, 9.0, v.widgets.hovered.weak_bg_fill.gamma_multiply(hk));
    }
    let glyph = Rect::from_center_size(pos2(rect.min.x + 22.0, rect.center().y), vec2(20.0, 14.0));
    shape_glyph(p, glyph, kind, fg);
    p.text(pos2(rect.min.x + 44.0, rect.center().y), Align2::LEFT_CENTER, label, FontId::proportional(14.5), fg);
    if selected {
        crate::gallery::ui_kit::icon_check(p, pos2(rect.right() - 18.0, rect.center().y), fg);
    }
    resp
}

// ---------- annotations modifiables (éditeur de GIF) ----------

/// Distance du point `q` au segment `a`-`b`.
fn seg_dist(q: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() > 0.0 { ((q - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
    q.distance(a + ab * t)
}

/// Hauteur d'une ligne de texte de taille `size`, comme dans `draw_text`.
pub(crate) fn line_h(size: f32) -> f32 {
    match FontRef::try_from_slice(FONT) {
        Ok(f) => {
            let sf = f.as_scaled(px(&f, size));
            sf.ascent() - sf.descent() + sf.line_gap()
        }
        Err(_) => size * PT * 1.2,
    }
}

/// Rectangle occupé par une annotation (pixels de l'image).
pub(crate) fn op_bounds(op: &Op) -> Rect {
    match op {
        Op::Pen { pts, w, .. } => {
            let r = pts.iter().fold(Rect::NOTHING, |r, p| r.union(Rect::from_min_max(*p, *p)));
            r.expand(*w / 2.0)
        }
        Op::Shape { a, b, w, kind, .. } => {
            let r = Rect::from_two_pos(*a, *b);
            let head = if matches!(kind, ShapeKind::Arrow | ShapeKind::DoubleArrow) { (*w * 4.0).max(18.0) } else { 0.0 };
            r.expand(*w / 2.0 + head)
        }
        Op::Highlight { a, b, .. } | Op::Blur { a, b } | Op::Crop { a, b } => Rect::from_two_pos(*a, *b),
        Op::Text { pos, text, size, .. } => {
            let w = FontRef::try_from_slice(FONT).map(|f| text.lines().map(|l| text_w(&f, *size, l)).fold(0.0, f32::max)).unwrap_or(*size);
            let n = text.lines().count().max(1) as f32;
            Rect::from_min_size(*pos, vec2(w.max(*size * 0.5), line_h(*size) * n))
        }
        Op::Step { pos, size, .. } => Rect::from_center_size(*pos, vec2(*size * 1.4, *size * 1.4)),
        Op::Erase { pts, w } => pts.iter().fold(Rect::NOTHING, |r, p| r.union(Rect::from_min_max(*p, *p))).expand(*w / 2.0),
    }
}

/// Le point `q` touche-t-il l'annotation (à `tol` pixels près) ? Les traits se touchent sur leur tracé,
/// les zones et le texte dans leur rectangle.
pub(crate) fn op_hit(op: &Op, q: Pos2, tol: f32) -> bool {
    match op {
        Op::Pen { pts, w, .. } => {
            if pts.len() == 1 {
                return q.distance(pts[0]) <= w / 2.0 + tol;
            }
            pts.windows(2).any(|s| seg_dist(q, s[0], s[1]) <= w / 2.0 + tol)
        }
        Op::Shape { kind: ShapeKind::Line | ShapeKind::Arrow | ShapeKind::DoubleArrow, a, b, w, .. } => seg_dist(q, *a, *b) <= w / 2.0 + tol,
        _ => op_bounds(op).expand(tol).contains(q),
    }
}

/// Déplace une annotation.
pub(crate) fn op_move(op: &mut Op, d: egui::Vec2) {
    match op {
        Op::Pen { pts, .. } | Op::Erase { pts, .. } => pts.iter_mut().for_each(|p| *p += d),
        Op::Shape { a, b, .. } | Op::Highlight { a, b, .. } | Op::Blur { a, b } | Op::Crop { a, b } => {
            *a += d;
            *b += d;
        }
        Op::Text { pos, .. } | Op::Step { pos, .. } => *pos += d,
    }
}

/// Poignées d'une annotation (ses deux points : coins d'un rectangle, bouts d'une flèche) ; aucune
/// pour un tracé, un texte ou une pastille, qui se déplacent seulement.
pub(crate) fn op_handles(op: &Op) -> Vec<Pos2> {
    match op {
        Op::Shape { a, b, .. } | Op::Highlight { a, b, .. } | Op::Blur { a, b } => vec![*a, *b],
        _ => Vec::new(),
    }
}

/// Met la poignée `i` (0 ou 1, voir `op_handles`) en `q`.
pub(crate) fn op_set_handle(op: &mut Op, i: usize, q: Pos2) {
    if let Op::Shape { a, b, .. } | Op::Highlight { a, b, .. } | Op::Blur { a, b } = op {
        if i == 0 {
            *a = q;
        } else {
            *b = q;
        }
    }
}

/// Couleur de l'annotation, si elle en a une.
pub(crate) fn op_color(op: &Op) -> Option<[u8; 3]> {
    match op {
        Op::Pen { col, .. } | Op::Shape { col, .. } | Op::Highlight { col, .. } | Op::Text { col, .. } | Op::Step { col, .. } => Some(*col),
        _ => None,
    }
}

pub(crate) fn op_set_color(op: &mut Op, c: [u8; 3]) {
    if let Op::Pen { col, .. } | Op::Shape { col, .. } | Op::Highlight { col, .. } | Op::Text { col, .. } | Op::Step { col, .. } = op {
        *col = c;
    }
}

/// Taille réglable de l'annotation : épaisseur du trait, ou taille du texte et des pastilles. Le
/// booléen dit si c'est une taille de texte.
pub(crate) fn op_size(op: &Op) -> Option<(f32, bool)> {
    match op {
        Op::Pen { w, .. } => Some((*w, false)),
        Op::Shape { kind: ShapeKind::RectFill | ShapeKind::EllipseFill, .. } => None,
        Op::Shape { w, .. } => Some((*w, false)),
        Op::Text { size, .. } | Op::Step { size, .. } => Some((*size, true)),
        _ => None,
    }
}

pub(crate) fn op_set_size(op: &mut Op, v: f32) {
    match op {
        Op::Pen { w, .. } | Op::Shape { w, .. } => *w = v,
        Op::Text { size, .. } | Op::Step { size, .. } => *size = v,
        _ => {}
    }
}

/// Icône et nom court d'une annotation (sur sa barre, sous la frise).
pub(crate) fn op_label(op: &Op) -> (&'static str, String) {
    use crate::i18n::tr;
    use crate::icons;
    match op {
        Op::Pen { .. } => (icons::PEN, tr("Stylo").to_string()),
        Op::Shape { kind, .. } => (icons::SHAPES, SHAPES.iter().find(|s| s.0 == *kind).map(|s| tr(s.1)).unwrap_or("").to_string()),
        Op::Highlight { .. } => (icons::HIGHLIGHT, tr("Surligneur").to_string()),
        Op::Blur { .. } => (icons::BLUR, tr("Flou").to_string()),
        Op::Text { text, .. } => (icons::TEXT, format!("« {} »", text.lines().next().unwrap_or(""))),
        Op::Step { n, .. } => (icons::STEP, format!("{} {n}", tr("Étape n°"))),
        Op::Erase { .. } => (icons::ERASER, tr("Gomme").to_string()),
        Op::Crop { .. } => (icons::CROP, tr("Rogner").to_string()),
    }
}

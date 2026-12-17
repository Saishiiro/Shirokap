// Page « Galerie » (clic sur « Galerie » dans le menu latéral), au choix dans Paramètres > Apparence :
// une constellation où chaque capture est une étoile, le logo de Shirokap qui respire, ou le logo
// fixe. Aux couleurs du thème ; l'animation ne tourne que quand la fenêtre est au premier plan, à
// 30 images par seconde au plus.
use super::*;
use std::hash::{Hash, Hasher};

/// Étoiles dessinées au plus (les captures les plus récentes) : le ciel reste léger.
const MAX_STARS: usize = 1500;
/// Une image toutes les 33 ms (30 i/s) : largement assez pour un ciel qui dérive lentement.
const FRAME: std::time::Duration = std::time::Duration::from_millis(33);

/// Nombre tiré du chemin, toujours le même : le ciel est identique d'une ouverture à l'autre.
fn seed(p: &Path) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    p.hash(&mut h);
    h.finish()
}

/// Valeur entre 0 et 1 tirée de `h` (une par `k`).
fn unit(h: u64, k: u64) -> f32 {
    let x = (h ^ k.wrapping_mul(0x9E37_79B9_7F4A_7C15)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    ((x ^ (x >> 31)) >> 40) as f32 / (1u64 << 24) as f32
}

/// Couleur d'une étoile selon le type de capture (fixe : la couleur d'accent pourrait ressembler à
/// l'une d'elles).
fn star_color(kind: u8, v: &egui::Visuals, _acc: Color32) -> Color32 {
    let dark = v.dark_mode;
    match kind {
        2 => if dark { col(167, 139, 250) } else { col(124, 58, 237) },  // GIF : violet
        3 => if dark { col(96, 165, 250) } else { col(37, 99, 235) },    // vidéo : bleu
        4 => if dark { col(251, 191, 36) } else { col(217, 119, 6) },    // clip : or
        _ => v.text_color(),                                              // photo : blanc (ou encre)
    }
}

/// Le logo de Shirokap dessiné aux couleurs du thème : carré arrondi en dégradé de la couleur
/// d'accent, losange évidé dans la couleur qui se lit dessus.
fn draw_logo(p: &egui::Painter, c: Pos2, s: f32, acc: Color32) {
    let top = acc.lerp_to_gamma(Color32::WHITE, 0.2);
    let bottom = acc.lerp_to_gamma(Color32::BLACK, 0.06);
    let shade = |y: f32| top.lerp_to_gamma(bottom, ((y - (c.y - s / 2.0)) / s).clamp(0.0, 1.0));
    let ring = on_accent(acc);
    // carré arrondi (rayon comme sur le vrai logo)
    let sq = rounded_poly(&[pos2(c.x - s / 2.0, c.y - s / 2.0), pos2(c.x + s / 2.0, c.y - s / 2.0), pos2(c.x + s / 2.0, c.y + s / 2.0), pos2(c.x - s / 2.0, c.y + s / 2.0)], 0.224 * s);
    gradient_fill(p, c, &sq, &shade);
    // losange : contour plein, puis le creux reprend le dégradé
    let diamond = |r: f32| [pos2(c.x, c.y - r), pos2(c.x + r, c.y), pos2(c.x, c.y + r), pos2(c.x - r, c.y)];
    let outer = rounded_poly(&diamond(0.283 * s), 0.07 * s);
    p.add(egui::Shape::convex_polygon(outer, ring, Stroke::NONE));
    let inner = rounded_poly(&diamond(0.111 * s), 0.025 * s);
    gradient_fill(p, c, &inner, &shade);
}

/// Polygone convexe aux coins arrondis (chaque coin remplacé par une petite courbe de rayon `r`).
fn rounded_poly(pts: &[Pos2], r: f32) -> Vec<Pos2> {
    let n = pts.len();
    let mut out = Vec::with_capacity(n * 8);
    for i in 0..n {
        let (a, p, b) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
        let t1 = p + (a - p).normalized() * r.min((a - p).length() / 2.0);
        let t2 = p + (b - p).normalized() * r.min((b - p).length() / 2.0);
        for k in 0..=7 {
            let u = k as f32 / 7.0;
            // courbe de Bézier du 2e degré : t1 → (coin) → t2
            let q = t1.to_vec2() * (1.0 - u) * (1.0 - u) + p.to_vec2() * 2.0 * u * (1.0 - u) + t2.to_vec2() * u * u;
            out.push(q.to_pos2());
        }
    }
    out
}

/// Remplit un polygone convexe d'un dégradé vertical (éventail depuis `c`), bord lissé par un trait fin.
fn gradient_fill(p: &egui::Painter, c: Pos2, pts: &[Pos2], shade: &dyn Fn(f32) -> Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(c, shade(c.y));
    for q in pts {
        mesh.colored_vertex(*q, shade(q.y));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    p.add(mesh);
    // bord lissé : un trait d'un demi-point le long du contour, de la couleur du bord
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        p.line_segment([a, b], Stroke::new(0.8_f32, shade((a.y + b.y) / 2.0)));
    }
}

/// Dessine le ciel : une étoile par capture (`seed` tiré de son chemin, son type, toute récente ?).
/// Renvoie l'étoile la plus proche de la souris (son rang et sa position).
fn draw_sky(p: &egui::Painter, sky: Rect, t: f32, v: &egui::Visuals, acc: Color32, stars: impl Iterator<Item = (u64, u8, bool)>, pointer: Option<Pos2>) -> Option<(usize, Pos2)> {
    let mut near: Option<(usize, f32, Pos2)> = None;
    for (i, (h, kind, fresh)) in stars.enumerate() {
        let depth = 0.35 + 0.65 * unit(h, 3); // proches : plus grosses, plus rapides
        let phase = unit(h, 4) * std::f32::consts::TAU;
        let x = (unit(h, 1) + t * 0.002 * depth).fract();
        let y = (unit(h, 2) + (t * 0.06 + phase).sin() * 0.004).rem_euclid(1.0);
        let pos = sky.min + vec2(x * sky.width(), y * sky.height());
        // scintillement, et fondu sur les bords (une étoile qui sort à droite revient à gauche)
        let twinkle = 0.55 + 0.45 * (0.5 + 0.5 * (t * (0.5 + depth) + phase).sin());
        let edge = (x / 0.04).min((1.0 - x) / 0.04).clamp(0.0, 1.0);
        let a = twinkle * (0.4 + 0.6 * depth) * edge;
        let r = 0.7 + 1.5 * depth + if kind >= 3 { 0.5 } else { 0.0 };
        let c = star_color(kind, v, acc);
        if depth > 0.8 {
            p.circle_filled(pos, r * 2.8, c.gamma_multiply(0.07 * a));
        }
        p.circle_filled(pos, r, c.gamma_multiply(a));
        // capture de moins de deux minutes : un anneau qui s'élargit
        if fresh {
            let k = (t * 0.8 + phase).fract();
            p.circle_stroke(pos, r + 3.0 + 14.0 * k, Stroke::new(1.2_f32, c.gamma_multiply((1.0 - k) * 0.7 * edge)));
        }
        if let Some(q) = pointer {
            let d = q.distance(pos);
            if d < 14.0 && near.is_none_or(|n| d < n.1) {
                near = Some((i, d, pos));
            }
        }
    }
    near.map(|(i, _, pos)| (i, pos))
}

impl App {
    pub(super) fn home_ui(&mut self, ui: &mut egui::Ui) {
        let area = ui.available_rect_before_wrap();
        ui.allocate_rect(area, Sense::hover());
        // pas d'animation quand la fenêtre est derrière les autres ou réduite
        let live = ui.ctx().input(|i| i.focused);
        let acc = accent_of(ui.visuals());
        match self.cfg.gallery_home.as_str() {
            "still" => draw_logo(ui.painter(), area.center(), logo_size(area), acc),
            "breathe" => {
                let t = ui.ctx().input(|i| i.time) as f32;
                // une respiration toutes les 5 secondes : le logo gonfle à peine, un halo l'entoure
                let b = 0.5 - 0.5 * (t * std::f32::consts::TAU / 5.0).cos();
                let s = logo_size(area) * (1.0 + 0.035 * b);
                let p = ui.painter();
                // halo en dégradé : des cercles de plus en plus grands et légers
                for i in 0..12 {
                    let k = i as f32 / 11.0;
                    p.circle_filled(area.center(), s * (0.6 + 0.4 * k) * (0.97 + 0.06 * b), acc.gamma_multiply(0.028 * (1.0 - k) * (0.45 + 0.55 * b)));
                }
                draw_logo(p, area.center(), s, acc);
                if live {
                    ui.ctx().request_repaint_after(FRAME);
                }
            }
            _ => self.constellation(ui, area, live),
        }
    }

    /// Chaque capture est une étoile (couleur selon son type) dans un ciel qui dérive lentement ; au
    /// survol, son nom et sa date, un clic l'ouvre. Une capture toute récente scintille.
    fn constellation(&mut self, ui: &mut egui::Ui, area: Rect, live: bool) {
        let ctx = ui.ctx().clone();
        let t = ctx.input(|i| i.time) as f32;
        let v = ui.visuals().clone();
        let acc = accent_of(&v);
        let p = ui.painter_at(area);
        let sky = area.shrink2(vec2(8.0, 8.0)).with_max_y(area.max.y - 34.0);
        let pointer = ctx.pointer_hover_pos().filter(|q| sky.contains(*q));
        let now = std::time::SystemTime::now();
        let stars = self.items.iter().take(MAX_STARS).map(|it| {
            let fresh = now.duration_since(it.modified).is_ok_and(|d| d.as_secs() < 120);
            (seed(&it.path), kind_of(&it.path), fresh)
        });
        let near = draw_sky(&p, sky, t, &v, acc, stars, pointer);
        // l'étoile sous la souris : un anneau, et une petite carte avec son type, sa date et son nom
        let resp = ui.interact(sky, egui::Id::new("home_sky"), Sense::click());
        if let Some((i, pos)) = near {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            let it = &self.items[i];
            let kind = kind_of(&it.path);
            let c = star_color(kind, &v, acc);
            p.circle_stroke(pos, 7.0, Stroke::new(1.5_f32, c));
            let (_, icon, name) = kinds()[kind as usize];
            let title = format!("{icon}  {name} · {}", ago(it.modified));
            let g1 = p.layout_no_wrap(title, FontId::new(13.0, egui::FontFamily::Name("bold".into())), v.text_color());
            let g2 = p.layout(file_name(&it.path), FontId::proportional(12.0), v.weak_text_color(), 260.0);
            let size = vec2(g1.size().x.max(g2.size().x), g1.size().y + 4.0 + g2.size().y) + vec2(24.0, 18.0);
            let mut at = pos + vec2(14.0, 10.0);
            if at.x + size.x > area.max.x {
                at.x = pos.x - 14.0 - size.x;
            }
            if at.y + size.y > area.max.y {
                at.y = pos.y - 10.0 - size.y;
            }
            let card = Rect::from_min_size(at, size);
            let shadow = egui::epaint::Shadow { offset: vec2(0.0, 4.0), blur: 14.0, spread: 0.0, color: Color32::from_black_alpha(if v.dark_mode { 100 } else { 40 }) };
            p.add(shadow.as_shape(card, 10.0));
            p.rect_filled(card, 10.0, v.window_fill);
            p.rect_stroke(card, 10.0, Stroke::new(1.0_f32, v.widgets.noninteractive.bg_stroke.color));
            let h1 = g1.size().y;
            p.galley(card.min + vec2(12.0, 9.0), g1, v.text_color());
            p.galley(card.min + vec2(12.0, 13.0 + h1), g2, v.weak_text_color());
            if resp.clicked() {
                self.open_from_home(i);
            }
        }
        // en bas : le nombre d'étoiles et la légende des couleurs
        let n = self.items.len();
        let mut job = egui::text::LayoutJob::default();
        let weak = v.weak_text_color();
        let f = FontId::proportional(12.5);
        let fmt = |color: Color32| egui::TextFormat { font_id: f.clone(), color, ..Default::default() };
        if n == 0 {
            job.append(tr("Ton ciel est encore vide : chaque capture y ajoutera une étoile."), 0.0, fmt(weak));
        } else {
            job.append(&trf("{0} étoiles · une par capture", &[&n]), 0.0, fmt(weak));
            for k in 1..=4u8 {
                job.append("●", 18.0, fmt(star_color(k, &v, acc)));
                job.append(kinds()[k as usize].2, 5.0, fmt(weak));
            }
        }
        let g = p.layout_job(job);
        p.galley(pos2(area.center().x - g.size().x / 2.0, area.max.y - 8.0 - g.size().y), g, weak);
        if live {
            ctx.request_repaint_after(FRAME);
        }
    }

    /// Ouvre une capture depuis la page « Galerie » : dans son onglet, sans autre filtre.
    fn open_from_home(&mut self, i: usize) {
        let Some(it) = self.items.get(i) else { return };
        self.kind = kind_of(&it.path);
        self.home = false;
        self.favs_only = false;
        self.folder.clear();
        self.search.clear();
        self.sel.clear();
        self.view = Some(i);
        self.view_dir = 0.0;
        self.save_state();
    }
}

/// Taille du logo au centre de la page.
fn logo_size(area: Rect) -> f32 {
    (area.width().min(area.height()) * 0.24).clamp(90.0, 170.0)
}

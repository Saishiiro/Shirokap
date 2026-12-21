// Page « Galerie » (clic sur « Galerie » dans le menu latéral) : le logo de Shirokap aux couleurs du
// thème, qui respire doucement ou reste fixe (Paramètres > Apparence), et dessous un bouton pour
// chaque onglet de la galerie. La respiration ne tourne que quand la fenêtre est au premier plan, à
// 30 images par seconde au plus.
use super::*;

/// Une image toutes les 33 ms (30 i/s) : largement assez pour une respiration de 5 secondes.
const FRAME: std::time::Duration = std::time::Duration::from_millis(33);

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

/// Bouton d'un onglet sous le logo : icône dans une pastille, nom, nombre de captures.
fn kind_button(ui: &mut egui::Ui, rect: Rect, icon: &str, name: &str, count: usize) -> egui::Response {
    let resp = ui.interact(rect, ui.id().with(("home_kind", name)), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let v = ui.visuals().clone();
    let acc = accent_of(&v);
    let hk = ui.ctx().animate_bool_with_time_and_easing(resp.id.with("hov"), resp.hovered(), crate::motion::t(anim::HOVER), egui::emath::easing::cubic_out);
    let r = rect.translate(vec2(0.0, -2.0 * hk)); // se soulève un peu au survol
    let p = ui.painter();
    p.rect_filled(r, 18.0, v.widgets.inactive.bg_fill.lerp_to_gamma(v.widgets.hovered.bg_fill, hk));
    p.rect_stroke(r, 18.0, Stroke::new(1.0_f32, v.widgets.inactive.bg_stroke.color.lerp_to_gamma(acc, hk)));
    // pastille : teinte légère de l'accent, pleine au survol (l'icône prend alors la couleur qui se lit dessus)
    // (tailles proportionnelles à la hauteur du bouton)
    let u = r.height() / 128.0;
    let tile = Rect::from_center_size(pos2(r.center().x, r.min.y + 40.0 * u), vec2(46.0, 46.0) * u);
    p.rect_filled(tile, 13.0 * u, acc.gamma_multiply(0.16 + 0.84 * hk));
    p.text(tile.center(), Align2::CENTER_CENTER, icon, FontId::proportional(22.0 * u), v.text_color().lerp_to_gamma(on_accent(acc), hk));
    p.text(pos2(r.center().x, r.min.y + 84.0 * u), Align2::CENTER_CENTER, name, FontId::new(16.5 * u, egui::FontFamily::Name("bold".into())), v.text_color());
    p.text(pos2(r.center().x, r.min.y + 106.0 * u), Align2::CENTER_CENTER, count.to_string(), FontId::proportional(14.0 * u), v.weak_text_color());
    resp
}

/// Dessine la page : le logo (qui respire, sauf `still`), et dessous un bouton par onglet avec son
/// nombre de captures (`totals`). Renvoie l'onglet cliqué.
fn home_page(ui: &mut egui::Ui, area: Rect, still: bool, totals: &[usize; 5]) -> Option<u8> {
    let acc = accent_of(ui.visuals());
    // les boutons : une rangée (plus étroits si la fenêtre l'est)
    let kinds = kinds();
    let n = kinds.len() as f32;
    // (assez grands pour remplir la page sur un grand écran, plus petits dans une petite fenêtre)
    let gap = 20.0;
    let bw = ((area.width() - 48.0 - gap * (n - 1.0)) / n).clamp(84.0, 168.0);
    let bh = (bw * 0.8).clamp(96.0, 132.0);
    // le logo, puis les boutons dessous : l'ensemble centré, le logo donc un peu au-dessus du milieu
    let s = (area.width().min(area.height()) * 0.24).clamp(96.0, 210.0);
    // les boutons d'abord (l'ensemble centré), puis le logo au-dessus, assez haut pour que son halo
    // (environ 1,05 fois sa taille autour de son centre) ne passe pas sur les boutons
    let near = 0.65 * s + 72.0;
    let top = area.center().y - (0.65 * s + near + bh) / 2.0 + 0.65 * s + near;
    let space = (1.1 * s + 8.0).max(near); // du centre du logo au haut des boutons
    // (dans une fenêtre basse, le logo reste entier : les boutons descendent alors un peu)
    let c = pos2(area.center().x, (top - space).max(area.top() + 0.6 * s + 8.0));
    let p = ui.painter();
    if still {
        draw_logo(p, c, s, acc);
    } else {
        // une respiration toutes les 5 secondes : le logo gonfle un peu, un halo l'entoure et s'élargit
        let t = ui.ctx().input(|i| i.time) as f32;
        let b = 0.5 - 0.5 * (t * std::f32::consts::TAU / 5.0).cos();
        for i in 0..14 {
            let k = i as f32 / 13.0;
            p.circle_filled(c, s * (0.6 + 0.5 * k) * (0.95 + 0.12 * b), acc.gamma_multiply(0.045 * (1.0 - k) * (0.35 + 0.65 * b)));
        }
        draw_logo(p, c, s * (1.0 + 0.06 * b), acc);
        // pas d'animation quand la fenêtre est derrière les autres ou réduite
        if ui.ctx().input(|i| i.focused) {
            ui.ctx().request_repaint_after(FRAME);
        }
    }
    let x0 = area.center().x - (bw * n + gap * (n - 1.0)) / 2.0;
    let mut pick = None;
    for (i, (k, icon, name)) in kinds.into_iter().enumerate() {
        let r = Rect::from_min_size(pos2(x0 + i as f32 * (bw + gap), c.y + space), vec2(bw, bh));
        if kind_button(ui, r, icon, name, totals[k as usize]).clicked() {
            pick = Some(k);
        }
    }
    pick
}

impl App {
    pub(super) fn home_ui(&mut self, ui: &mut egui::Ui) {
        let area = ui.available_rect_before_wrap();
        ui.allocate_rect(area, Sense::hover());
        let totals = self.vis_groups().totals;
        // (animations désactivées : le logo ne respire pas)
        if let Some(k) = home_page(ui, area, self.cfg.gallery_home == "still" || crate::motion::off(), &totals) {
            self.pick_kind(k);
        }
    }
}

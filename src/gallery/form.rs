//! Briques des pages de réglages : en-tête de rubrique, groupes de lignes, interrupteur,
//! sélecteur en pilule, réglage numérique − champ +, champ de raccourci.
use super::*;

/// Coins extérieurs d'un groupe de lignes, et coins entre deux lignes d'un même groupe.
const R_OUT: f32 = 14.0;
const R_IN: f32 = 6.0;

/// En-tête d'une rubrique : grande tuile d'icône (couleur d'accent), titre et explication.
pub(crate) fn page_head(ui: &mut egui::Ui, icon: &str, title: &str, sub: &str) {
    let acc = accent_of(ui.visuals());
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
        ui.painter().rect_filled(r, 13.0, acc);
        ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(21.0), on_accent(acc));
        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(bold_text(title, 20.0));
            ui.add(egui::Label::new(egui::RichText::new(sub).size(13.5).color(ui.visuals().weak_text_color())).wrap());
        });
    });
    ui.add_space(16.0);
}

/// Fonds des lignes d'un groupe, posés une fois le groupe terminé (on sait alors laquelle est la
/// dernière), avec la lueur d'une ligne cherchée dans la palette de commandes (0 à 1).
pub(crate) struct Rows {
    bgs: Vec<(egui::layers::ShapeIdx, Rect, f32)>,
}

/// Réglage cherché dans la palette de commandes : le titre de sa ligne, quand il a été choisi, et si
/// la page a déjà défilé jusqu'à lui.
#[derive(Clone)]
struct Flash {
    title: String,
    t0: f64,
    scrolled: bool,
}

fn flash_id() -> egui::Id {
    egui::Id::new("settings_flash")
}

/// Fait ressortir la ligne de ce réglage (titre tel qu'affiché) : la page défile jusqu'à elle, et
/// elle s'illumine deux fois de la couleur d'accent.
pub(crate) fn flash_row(ctx: &egui::Context, title: &str) {
    let t0 = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(flash_id(), Flash { title: title.to_string(), t0, scrolled: false }));
}

/// Lueur de la ligne `title` à cet instant (0 : aucune), et défilement jusqu'à elle la première fois.
fn flash_of(ui: &egui::Ui, title: &str, rect: Rect) -> f32 {
    const LONG: f32 = 2.4;
    let Some(mut f) = ui.ctx().data(|d| d.get_temp::<Flash>(flash_id())) else { return 0.0 };
    if f.title != title {
        return 0.0;
    }
    let t = (ui.input(|i| i.time) - f.t0) as f32;
    if t > LONG {
        ui.ctx().data_mut(|d| d.remove::<Flash>(flash_id()));
        return 0.0;
    }
    if !f.scrolled {
        ui.scroll_to_rect(rect, Some(egui::Align::Center));
        f.scrolled = true;
        ui.ctx().data_mut(|d| d.insert_temp(flash_id(), f));
    }
    ui.ctx().request_repaint();
    // deux pulsations, puis elle s'éteint doucement
    let pulse = 0.5 - 0.5 * (t * std::f32::consts::TAU / 0.8).cos();
    let fade = (1.0 - (t - 1.6).max(0.0) / (LONG - 1.6)).clamp(0.0, 1.0);
    if t < 1.6 {
        0.35 + 0.65 * pulse
    } else {
        0.35 * fade
    }
}

/// Groupe de réglages : un titre discret, puis des lignes collées les unes aux autres, avec des coins
/// arrondis en haut du groupe et en bas.
pub(crate) fn group(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui, &mut Rows)) {
    if !title.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            ui.label(egui::RichText::new(title).size(14.0).family(egui::FontFamily::Name("bold".into())).color(ui.visuals().weak_text_color()));
        });
    }
    let mut rows = Rows { bgs: Vec::new() };
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        add(ui, &mut rows);
    });
    let fill = ui.visuals().faint_bg_color;
    let acc = accent_of(ui.visuals());
    let n = rows.bgs.len();
    for (i, (idx, rect, glow)) in rows.bgs.into_iter().enumerate() {
        let top = if i == 0 { R_OUT } else { R_IN };
        let bot = if i + 1 == n { R_OUT } else { R_IN };
        let rounding = Rounding { nw: top, ne: top, sw: bot, se: bot };
        let shape = if glow > 0.0 {
            // la ligne cherchée : teintée de la couleur d'accent, avec un contour
            egui::epaint::RectShape::new(rect, rounding, fill.lerp_to_gamma(acc, 0.22 * glow), Stroke::new(2.0_f32, acc.gamma_multiply(glow)))
        } else {
            egui::epaint::RectShape::filled(rect, rounding, fill)
        };
        ui.painter().set(idx, shape);
    }
    ui.add_space(18.0);
}

/// Titre et explication d'une ligne.
fn texts(ui: &mut egui::Ui, title: &str, desc: &str) {
    ui.spacing_mut().item_spacing.y = 3.0;
    ui.label(bold_text(title, 15.0));
    if !desc.is_empty() {
        ui.add(egui::Label::new(egui::RichText::new(desc).size(13.0).color(ui.visuals().weak_text_color())).wrap());
    }
}

/// Largeur de la ligne en cours, pour les réglages qui doivent se serrer dans une petite fenêtre.
fn room_id() -> egui::Id {
    egui::Id::new("row_room")
}

/// Contenu d'une ligne, sur la largeur de la page et jamais plus : un réglage trop large (un nom de micro
/// très long) élargissait toutes les lignes suivantes.
fn line<R>(ui: &mut egui::Ui, margin: egui::Margin, add: impl FnOnce(&mut egui::Ui) -> R) -> (Rect, R) {
    let area = ui.available_rect_before_wrap();
    let inner_w = (area.width() - margin.sum().x).max(80.0);
    ui.data_mut(|d| d.insert_temp(room_id(), inner_w));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::top_down(egui::Align::Min)));
    let res = egui::Frame::none().inner_margin(margin).show(&mut child, |ui| {
        ui.set_width(inner_w);
        add(ui)
    });
    ui.data_mut(|d| d.remove::<f32>(room_id()));
    let rect = Rect::from_min_size(res.response.rect.min, vec2(inner_w + margin.sum().x, res.response.rect.height()));
    ui.advance_cursor_after_rect(rect);
    (rect, res.inner)
}

/// Texte d'une liste déroulante, coupé par « … » s'il ne tient pas dans une ligne. À appeler avant la ligne.
pub(crate) fn fit_list(ui: &egui::Ui, text: &str) -> String {
    let s = ui.spacing();
    let room = ui.available_width() - 36.0 - 2.0 * s.button_padding.x - s.icon_width - s.icon_spacing - 2.0;
    let font = egui::TextStyle::Button.resolve(ui.style());
    let wide = |t: &str| ui.painter().layout_no_wrap(t.to_string(), font.clone(), Color32::PLACEHOLDER).size().x > room;
    if !wide(text) {
        return text.to_string();
    }
    let mut t = text.to_string();
    while t.pop().is_some() && wide(&format!("{}…", t.trim_end())) {}
    format!("{}…", t.trim_end())
}

/// Place sur un disque : son nom et ce qui reste, au-dessus d'une barre remplie par ce qui est pris (de 0 à 1),
/// rouge quand il est presque plein.
pub(crate) fn disk_bar(ui: &mut egui::Ui, name: &str, left: &str, used: f32, low: bool) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
    let v = ui.visuals();
    // presque plein : l'icône change aussi, le rouge seul se voit mal sur certains thèmes
    let (color, icon, icon_col, left_col) = if low { (RED, icons::ALERT, v.text_color(), v.text_color()) } else { (accent_of(v), icons::HARD_DRIVE, accent_of(v), v.weak_text_color()) };
    let p = ui.painter();
    let y = r.min.y + 9.0;
    p.text(pos2(r.min.x, y), Align2::LEFT_CENTER, icon, FontId::proportional(16.0), icon_col);
    p.text(pos2(r.min.x + 24.0, y), Align2::LEFT_CENTER, name, FontId::new(13.5, egui::FontFamily::Name("bold".into())), v.text_color());
    p.text(pos2(r.max.x, y), Align2::RIGHT_CENTER, left, FontId::proportional(13.0), left_col);
    let bar = Rect::from_min_max(pos2(r.min.x, r.max.y - 9.0), r.max);
    p.rect(bar, 4.5, v.extreme_bg_color, v.widgets.inactive.bg_stroke);
    let mut fill = bar;
    fill.set_width((bar.width() * used.clamp(0.0, 1.0)).max(bar.height()));
    p.rect_filled(fill, 4.5, color);
}

/// Place pour un nombre, mesurée sur le plus long qu'il puisse afficher (`widest`), avec le chiffre le plus
/// large : ce qui est à côté ne bouge pas quand il passe de 99 à 100.
pub(crate) fn number_room(ui: &egui::Ui, widest: &str, font: &FontId) -> f32 {
    let w = |t: String| ui.painter().layout_no_wrap(t, font.clone(), Color32::PLACEHOLDER).size().x;
    ('0'..='9').map(|d| w(widest.chars().map(|c| if c.is_ascii_digit() { d } else { c }).collect())).fold(0.0, f32::max).ceil()
}

/// Nombre réglable (glisser ou écrire) à largeur fixe, pour que la barre d'à côté ne bouge jamais.
pub(crate) fn number(ui: &mut egui::Ui, value: egui::DragValue, widest: &str) -> egui::Response {
    let room = number_room(ui, widest, &ui.style().drag_value_text_style.resolve(ui.style()));
    let pad = 2.0 * ui.spacing().button_padding.x;
    ui.scope(|ui| {
        // quand on écrit le nombre, egui ajoute les marges à cette largeur ; sinon, elles sont dedans
        let writing = ui.memory(|m| m.has_focus(ui.next_auto_id()));
        ui.spacing_mut().interact_size.x = if writing { room } else { room + pad };
        ui.add(value)
    })
    .inner
}

/// Barre de réglage, avec son nombre à côté (réglable lui aussi).
pub(crate) fn slider<N: egui::emath::Numeric + std::fmt::Display>(ui: &mut egui::Ui, v: &mut N, range: std::ops::RangeInclusive<N>, unit: &str) {
    ui.spacing_mut().slider_width = 160.0;
    ui.add(egui::Slider::new(v, range.clone()).show_value(false));
    let widest = format!("{}{unit}", range.end());
    number(ui, egui::DragValue::new(v).range(range).suffix(unit), &widest);
}

/// Comme `ui.horizontal`, avec tous les éléments centrés sur le même axe. egui centre chacun dans la
/// hauteur que la ligne a au moment où il le pose : un élément plus haut, posé ensuite, laissait les
/// premiers quelques pixels trop haut. La hauteur de la ligne est donc retenue d'une image à l'autre.
pub(crate) fn even_row<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<R> {
    let id = ui.next_auto_id().with("even_row");
    let low = ui.spacing().interact_size.y;
    let h = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(low);
    let r = row_of(ui, h, false, add);
    let now = r.response.rect.height().max(low);
    if (now - h).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(id, now));
        ui.ctx().request_repaint();
    }
    r
}

/// Ligne dont la hauteur `h` est connue d'avance (voir `even_row`).
pub(crate) fn row_of<R>(ui: &mut egui::Ui, h: f32, wrap: bool, add: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<R> {
    let w = ui.available_size_before_wrap().x;
    ui.allocate_ui_with_layout(vec2(w, h), egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(wrap), add)
}

/// Une ligne : titre et explication à gauche, réglage calé à droite. Si la place manque, le réglage
/// passe sous le texte. La largeur du réglage est mesurée à chaque image pour le caler au bord droit.
pub(crate) fn row<R>(ui: &mut egui::Ui, rows: &mut Rows, title: &str, desc: &str, control: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let bg = ui.painter().add(egui::Shape::Noop);
    let inner_w = (ui.available_width() - 36.0).max(80.0);
    let id = ui.id().with(("row_ctrl", title));
    // (et la hauteur du texte, pour le centrer face au réglage)
    let (ctrl_w, text_h) = ui.ctx().data(|d| d.get_temp::<(f32, f32)>(id)).unwrap_or((inner_w * 0.4, 0.0));
    let left_w = inner_w - ctrl_w - 24.0;
    let side = left_w >= 200.0_f32.min(inner_w * 0.45);
    let (rect, inner) = line(ui, egui::Margin::symmetric(18.0, 14.0), |ui| {
        let (inner, w, th) = if side {
            even_row(ui, |ui| {
                let t = ui.allocate_ui_with_layout(vec2(left_w, text_h), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(left_w);
                    texts(ui, title, desc);
                });
                ui.add_space(24.0 - ui.spacing().item_spacing.x);
                let r = even_row(ui, control);
                (r.inner, r.response.rect.width(), t.response.rect.height())
            })
            .inner
        } else {
            ui.scope(|ui| texts(ui, title, desc));
            ui.add_space(6.0);
            let r = even_row(ui, control);
            (r.inner, r.response.rect.width(), text_h)
        };
        if (w - ctrl_w).abs() > 0.5 || (th - text_h).abs() > 0.5 {
            ui.ctx().data_mut(|d| d.insert_temp(id, (w, th)));
            ui.ctx().request_repaint();
        }
        inner
    });
    rows.bgs.push((bg, rect, flash_of(ui, title, rect)));
    inner
}

/// Une ligne dont le réglage prend toute la largeur, sous le texte (champs, listes de vignettes…).
pub(crate) fn row_below<R>(ui: &mut egui::Ui, rows: &mut Rows, title: &str, desc: &str, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let bg = ui.painter().add(egui::Shape::Noop);
    let (rect, inner) = line(ui, egui::Margin::symmetric(18.0, 14.0), |ui| {
        ui.scope(|ui| texts(ui, title, desc));
        ui.add_space(4.0);
        content(ui)
    });
    rows.bgs.push((bg, rect, flash_of(ui, title, rect)));
    inner
}

/// Ligne d'information : une icône et un texte (aide des raccourcis, par exemple).
pub(crate) fn row_info(ui: &mut egui::Ui, rows: &mut Rows, icon: &str, text: &str) {
    let bg = ui.painter().add(egui::Shape::Noop);
    let (rect, _) = line(ui, egui::Margin::symmetric(16.0, 11.0), |ui| {
        ui.horizontal(|ui| {
            let acc = accent_of(ui.visuals());
            ui.label(egui::RichText::new(icon).size(16.0).color(acc));
            ui.add_space(4.0);
            ui.add(egui::Label::new(egui::RichText::new(text).size(13.5)).wrap());
        });
    });
    rows.bgs.push((bg, rect, 0.0));
}

/// Interrupteur : une piste qui se remplit de la couleur d'accent, avec une pastille qui glisse.
pub(crate) fn toggle(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(48.0, 32.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let value = *on;
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, value, ""));
    let k = ui.ctx().animate_bool_with_time_and_easing(resp.id, value, crate::motion::t(0.22), egui::emath::easing::cubic_out);
    let hk = ui.ctx().animate_bool_with_time(resp.id.with("hov"), resp.hovered(), crate::motion::t(super::anim::HOVER));
    let v = ui.visuals();
    let acc = accent_of(v);
    let track = Rect::from_center_size(rect.center(), vec2(44.0, 26.0));
    let p = ui.painter();
    p.rect_filled(track, 13.0, v.extreme_bg_color.lerp_to_gamma(acc, k));
    if k < 0.99 {
        let st = v.widgets.inactive.bg_stroke.color.lerp_to_gamma(v.widgets.hovered.bg_stroke.color, hk);
        p.rect_stroke(track, 13.0, Stroke::new(1.0_f32, st.gamma_multiply(1.0 - k)));
    }
    // pastille : blanche sur la couleur d'accent (ou de la teinte des boutons si l'accent est très clair)
    let lum = 0.299 * acc.r() as f32 + 0.587 * acc.g() as f32 + 0.114 * acc.b() as f32;
    let knob_on = if lum > 190.0 { v.widgets.inactive.bg_fill } else { Color32::WHITE };
    let knob = v.weak_text_color().lerp_to_gamma(knob_on, k);
    let x = egui::lerp((track.left() + 13.0)..=(track.right() - 13.0), k);
    let c = pos2(x, track.center().y);
    p.circle_filled(c + vec2(0.0, 1.0), 10.0, Color32::from_black_alpha(40));
    p.circle_filled(c, 10.0 + hk, knob);
    resp
}

/// Barre de progression (couleur d'accent ; rail creusé dans les thèmes sombres, teinte des boutons
/// dans les clairs, où le fond creusé serait blanc sur blanc) suivie du pourcentage, sur une largeur
/// fixe pour que rien ne bouge pendant l'avancement.
pub(crate) fn progress(ui: &mut egui::Ui, frac: f32) -> egui::Response {
    let frac = frac.clamp(0.0, 1.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(200.0, 26.0), Sense::hover());
    let v = ui.visuals();
    let track = Rect::from_min_size(pos2(rect.min.x, rect.center().y - 4.0), vec2(150.0, 8.0));
    let p = ui.painter();
    p.rect_filled(track, 4.0, if v.dark_mode { v.extreme_bg_color } else { v.widgets.inactive.weak_bg_fill });
    p.rect_stroke(track, 4.0, Stroke::new(1.0_f32, v.widgets.inactive.bg_stroke.color));
    if frac > 0.0 {
        let w = (track.width() * frac).max(8.0);
        p.rect_filled(Rect::from_min_size(track.min, vec2(w, track.height())), 4.0, accent_of(v));
    }
    let pct = (frac * 100.0).floor() as u32;
    let label = if crate::i18n::lang() == crate::i18n::FR { format!("{pct} %") } else { format!("{pct}%") };
    p.text(pos2(rect.max.x, rect.center().y), Align2::RIGHT_CENTER, label, FontId::proportional(13.5), v.text_color());
    resp
}

/// Ligne avec un interrupteur. Renvoie vrai si on vient de le basculer.
pub(crate) fn toggle_row(ui: &mut egui::Ui, rows: &mut Rows, title: &str, desc: &str, on: &mut bool) -> bool {
    row(ui, rows, title, desc, |ui| toggle(ui, on).changed())
}

/// Sélecteur en pilule : la pastille de la couleur d'accent glisse sous l'option choisie.
pub(crate) fn segmented<T: PartialEq + Clone>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let font = FontId::new(13.5, egui::FontFamily::Name("bold".into()));
    let h = 32.0;
    let galleys: Vec<_> = options.iter().map(|(_, t)| ui.painter().layout_no_wrap(t.to_string(), font.clone(), Color32::PLACEHOLDER)).collect();
    let total = |pad: f32| galleys.iter().map(|g| g.size().x + pad).sum::<f32>() + 2.0 * (options.len().saturating_sub(1)) as f32 + 8.0;
    // petite fenêtre : les options se serrent pour tenir dans la ligne
    let room = ui.data(|d| d.get_temp::<f32>(room_id())).unwrap_or(f32::INFINITY);
    let pad = (30.0 - (total(30.0) - room).max(0.0) / options.len().max(1) as f32).max(8.0);
    let widths: Vec<f32> = galleys.iter().map(|g| g.size().x + pad).collect();
    let total = total(pad);
    let (rect, resp) = ui.allocate_exact_size(vec2(total, h + 8.0), Sense::hover());
    let id = resp.id;
    let v = ui.visuals().clone();
    let acc = accent_of(&v);
    let mut changed = false;
    let mut x = rect.min.x + 4.0;
    let mut cells = Vec::with_capacity(options.len());
    for (i, (opt, _)) in options.iter().enumerate() {
        let r = Rect::from_min_size(pos2(x, rect.min.y + 4.0), vec2(widths[i], h));
        let cell = ui.interact(r, id.with(i), Sense::click());
        if cell.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if cell.clicked() && *value != *opt {
            *value = opt.clone();
            changed = true;
        }
        let hk = ui.ctx().animate_bool_with_time(cell.id.with("hov"), cell.hovered(), crate::motion::t(super::anim::HOVER));
        cells.push((r, hk));
        x += widths[i] + 2.0;
    }
    let p = ui.painter();
    p.rect_filled(rect, (h + 8.0) / 2.0, v.extreme_bg_color);
    let sel = options.iter().position(|(o, _)| *o == *value);
    for (i, (r, hk)) in cells.iter().enumerate() {
        if Some(i) != sel && *hk > 0.01 {
            p.rect_filled(*r, h / 2.0, v.widgets.hovered.weak_bg_fill.gamma_multiply(0.7 * hk));
        }
    }
    // la pastille glisse d'une option à l'autre, freinée à la fin (position relative au sélecteur,
    // pour ne pas glisser au défilement) ; le texte passe en clair quand elle passe dessous
    let origin = rect.min.to_vec2();
    let mark = sel.map(|s| slide(ui.ctx(), id.with("mark"), cells[s].0.translate(-origin), 1.0).translate(origin));
    if let Some(m) = mark {
        p.rect_filled(m, h / 2.0, acc);
    }
    for (i, g) in galleys.into_iter().enumerate() {
        let (r, hk) = cells[i];
        let cover = mark.map(|m| ((m.max.x.min(r.max.x) - m.min.x.max(r.min.x)) / r.width()).clamp(0.0, 1.0)).unwrap_or(0.0);
        let base = v.weak_text_color().lerp_to_gamma(v.text_color(), hk);
        p.galley(r.center() - g.size() / 2.0, g, lerp_col(base, on_accent(acc), cover));
    }
    changed
}

/// Bouton rond avec une icône (− et + des réglages numériques).
fn round_button(ui: &mut egui::Ui, icon: &str, enabled: bool) -> egui::Response {
    ui.add_enabled(enabled, egui::Button::new(egui::RichText::new(icon).size(15.0)).rounding(19.0).min_size(vec2(38.0, 38.0)))
}

/// Réglage numérique : − [ valeur unité ] +. On peut aussi taper la valeur ; Maj + clic avance de 10 pas.
pub(crate) fn stepper(ui: &mut egui::Ui, salt: &str, value: &mut u32, range: std::ops::RangeInclusive<u32>, step: u32, unit: &str) -> bool {
    let (lo, hi) = (*range.start(), *range.end());
    let mut changed = false;
    let id = ui.id().with(("stepper", salt));
    even_row(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let big = if ui.input(|i| i.modifiers.shift) { 10 } else { 1 };
        if round_button(ui, icons::MINUS, *value > lo).clicked() {
            *value = value.saturating_sub(step * big).max(lo);
            changed = true;
        }
        let v = ui.visuals().clone();
        let mut buf = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| value.to_string());
        let mut focused = false;
        egui::Frame::none()
            .fill(v.extreme_bg_color)
            .stroke(v.widgets.inactive.bg_stroke)
            .rounding(12.0)
            .inner_margin(egui::Margin { left: 6.0, right: 12.0, top: 0.0, bottom: 0.0 })
            .show(ui, |ui| {
                even_row(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let w = ui.painter().layout_no_wrap(hi.to_string(), FontId::new(15.0, egui::FontFamily::Name("bold".into())), Color32::WHITE).size().x + 14.0;
                    let te = egui::TextEdit::singleline(&mut buf)
                        .frame(false)
                        .desired_width(w)
                        .margin(vec2(4.0, 10.0))
                        .font(FontId::new(15.0, egui::FontFamily::Name("bold".into())));
                    let r = ui.add(te);
                    if r.changed() {
                        buf.retain(|c| c.is_ascii_digit());
                        let n: u32 = buf.parse().unwrap_or(lo);
                        let n = n.clamp(lo, hi);
                        if n != *value {
                            *value = n;
                            changed = true;
                        }
                    }
                    focused = r.has_focus();
                    ui.label(egui::RichText::new(unit).size(13.5).color(v.weak_text_color()));
                });
            });
        if !focused {
            buf = value.to_string(); // hors saisie, le champ montre la valeur réelle (bornée)
        }
        ui.data_mut(|d| d.insert_temp(id, buf));
        if round_button(ui, icons::PLUS, *value < hi).clicked() {
            *value = value.saturating_add(step * big).min(hi);
            changed = true;
        }
    });
    changed
}

/// Champ de texte aux proportions des autres réglages (hauteur 38, coins arrondis).
pub(crate) fn field(ui: &mut egui::Ui, text: &mut String, hint: &str, width: f32) -> egui::Response {
    // l'exemple en gris, comme les descriptions : de la couleur du texte, il avait l'air déjà rempli
    let hint = egui::RichText::new(hint).color(ui.visuals().weak_text_color());
    ui.add(egui::TextEdit::singleline(text).desired_width(width).margin(vec2(12.0, 10.0)).hint_text(hint))
}

/// Donne la main à un champ avec tout son texte sélectionné : taper le remplace, comme dans l'explorateur.
pub(crate) fn focus_all(ui: &egui::Ui, r: &egui::Response, text: &str) {
    use egui::text::{CCursor, CCursorRange};
    r.request_focus();
    let mut state = egui::TextEdit::load_state(ui.ctx(), r.id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(text.chars().count()))));
    state.store(ui.ctx(), r.id);
}

/// Bouton secondaire en pilule (teinte des boutons), avec une icône.
pub(crate) fn pill(ui: &mut egui::Ui, icon: &str, label: &str) -> egui::Response {
    let text = if icon.is_empty() { label.to_string() } else { ic(icon, label) };
    ui.add(egui::Button::new(text).rounding(18.0).min_size(vec2(0.0, 36.0)).stroke(Stroke::NONE))
}

/// Bouton rond avec une seule icône (annuler, rétablir…) : l'icône assez grande, de la couleur de texte
/// la plus lisible sur son fond (selon le thème). Désactivé, il reste visible (même fond, icône pâle)
/// au lieu de presque disparaître.
pub(crate) fn icon_pill(ui: &mut egui::Ui, icon: &str, enabled: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(42.0, 36.0), if enabled { Sense::click() } else { Sense::hover() });
    let v = ui.visuals();
    let hot = enabled && (resp.hovered() || resp.has_focus());
    let fill = if hot { v.widgets.hovered.weak_bg_fill } else { v.widgets.inactive.weak_bg_fill };
    // la couleur de texte la plus lisible sur ce fond (selon le thème, celle des boutons ou la plus marquée)
    let best = [v.widgets.inactive.text_color(), v.strong_text_color(), v.text_color()]
        .into_iter()
        .max_by(|a, b| crate::gallery::ui_kit::contrast(*a, fill).total_cmp(&crate::gallery::ui_kit::contrast(*b, fill)))
        .unwrap_or(v.text_color());
    let color = if enabled { best } else { best.gamma_multiply(0.38) };
    ui.painter().rect_filled(rect, 18.0, fill);
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, icon, egui::FontId::proportional(18.0), color);
    if hot {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Bouton principal : pilule pleine de la couleur d'accent, texte en gras.
pub(crate) fn accent_pill(ui: &mut egui::Ui, icon: &str, label: &str) -> egui::Response {
    let acc = accent_of(ui.visuals());
    let text = if icon.is_empty() { label.to_string() } else { ic(icon, label) };
    let t = egui::RichText::new(text).color(on_accent(acc)).family(egui::FontFamily::Name("bold".into()));
    ui.add(egui::Button::new(t).fill(acc).stroke(Stroke::NONE).rounding(18.0).min_size(vec2(0.0, 36.0)))
}

/// Rouge plein des boutons qui suppriment (texte blanc dessus), le même sur tous les thèmes.
pub(crate) const RED: Color32 = Color32::from_rgb(220, 60, 60);

/// Bouton principal d'une action qui supprime : pilule pleine rouge, texte blanc en gras.
pub(crate) fn danger_pill(ui: &mut egui::Ui, icon: &str, label: &str) -> egui::Response {
    let t = egui::RichText::new(ic(icon, label)).color(Color32::WHITE).family(egui::FontFamily::Name("bold".into()));
    ui.add(egui::Button::new(t).fill(RED).stroke(Stroke::NONE).rounding(18.0).min_size(vec2(0.0, 36.0)))
}

/// Pilule secondaire dont le texte a sa propre couleur (favori doré, corbeille rouge…).
pub(crate) fn tinted_pill(ui: &mut egui::Ui, icon: &str, label: &str, color: Color32) -> egui::Response {
    let text = if icon.is_empty() { label.to_string() } else { ic(icon, label) };
    ui.add(egui::Button::new(egui::RichText::new(text).color(color)).rounding(18.0).min_size(vec2(0.0, 36.0)).stroke(Stroke::NONE))
}

/// Bouton discret : transparent, il ne prend une teinte qu'au survol.
pub(crate) fn ghost(ui: &mut egui::Ui, icon: &str, label: &str) -> egui::Response {
    let text = if icon.is_empty() { label.to_string() } else { ic(icon, label) };
    ui.add(egui::Button::new(text).fill(Color32::TRANSPARENT).stroke(Stroke::NONE).rounding(18.0).min_size(vec2(0.0, 36.0)))
}

/// Remet un raccourci tapé à la main sous la forme comprise par Windows : noms français, allemands
/// ou espagnols des touches (Maj, Strg, Espace…), espaces autour des « + », minuscules.
pub(crate) fn normalize_hotkey(s: &str) -> String {
    let parts: Vec<String> = s
        .split('+')
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .map(|p| {
            let l = p.to_lowercase();
            let canon = match l.as_str() {
                "maj" | "shift" | "umschalt" | "mayús" | "mayus" | "shift ⇧" => "Shift",
                "ctrl" | "control" | "strg" | "contrôle" | "controle" => "Ctrl",
                "alt" => "Alt",
                "win" | "windows" | "super" | "meta" => "Super",
                "espace" | "space" | "leertaste" | "espacio" => "Space",
                "suppr" | "del" | "delete" | "entf" | "supr" => "Delete",
                "inser" | "ins" | "insert" | "einfg" => "Insert",
                "impr. écran" | "impr écran" | "imprécran" | "printscreen" | "print" | "druck" | "impr" => "PrintScreen",
                "pause" => "Pause",
                "origine" | "home" | "pos1" | "inicio" => "Home",
                "fin" | "end" | "ende" => "End",
                "pg. préc." | "pgprec" | "pageup" | "bild↑" | "repág" => "PageUp",
                "pg. suiv." | "pgsuiv" | "pagedown" | "bild↓" | "avpág" => "PageDown",
                "haut" | "up" | "↑" => "Up",
                "bas" | "down" | "↓" => "Down",
                "gauche" | "left" | "←" => "Left",
                "droite" | "right" | "→" => "Right",
                "tab" | "tabulation" => "Tab",
                _ => "",
            };
            if !canon.is_empty() {
                canon.to_string()
            } else if (l.len() > 1 && l.starts_with('f') && l[1..].parse::<u8>().is_ok()) || l.chars().count() == 1 {
                l.to_uppercase()
            } else {
                p.to_string()
            }
        })
        .collect();
    parts.join("+")
}

/// Ligne d'un raccourci : nom, champ (on peut y écrire la combinaison), « Enregistrer » pour l'appuyer
/// au clavier, « Désactiver ». Dessous : erreur ou avertissement éventuel.
pub(crate) fn hotkey_row(ui: &mut egui::Ui, rows: &mut Rows, label: &str, val: &mut String, rec: &mut Option<usize>, idx: usize) {
    let bg = ui.painter().add(egui::Shape::Noop);
    let inner_w = (ui.available_width() - 30.0).max(80.0);
    let recording = *rec == Some(idx);
    let res = egui::Frame::none().inner_margin(egui::Margin { left: 18.0, right: 12.0, top: 10.0, bottom: 10.0 }).show(ui, |ui| {
        ui.set_width(inner_w);
        let v = ui.visuals().clone();
        let acc = accent_of(&v);
        ui.horizontal_wrapped(|ui| {
            // sans nom (fenêtre « Raccourci » du tray, dont le titre le donne déjà) : pas de colonne de nom
            if !label.is_empty() {
                let lw = (inner_w * 0.32).clamp(140.0, 210.0);
                ui.allocate_ui_with_layout(vec2(lw, 38.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_min_size(vec2(lw, 38.0));
                    ui.add(egui::Label::new(bold_text(label, 15.0)).truncate());
                });
            }
            if recording {
                // le champ attend les touches : contour de la couleur d'accent
                egui::Frame::none()
                    .fill(v.extreme_bg_color)
                    .stroke(Stroke::new(1.5_f32, acc))
                    .rounding(12.0)
                    .inner_margin(egui::Margin::symmetric(12.0, 9.0))
                    .show(ui, |ui| {
                        ui.set_width(196.0);
                        ui.horizontal(|ui| {
                            let (d, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                            ui.painter().circle_filled(d.center(), 3.5, acc);
                            ui.label(egui::RichText::new(tr("Appuie sur les touches…")).color(acc.lerp_to_gamma(v.text_color(), 0.35)));
                        });
                    });
                if pill(ui, "", tr("Annuler")).clicked() {
                    *rec = None;
                }
            } else {
                let r = field(ui, val, tr("désactivé"), 196.0);
                if r.lost_focus() {
                    *val = normalize_hotkey(val);
                }
                if pill(ui, icons::KEYBOARD, tr("Enregistrer|raccourci")).on_hover_text(tr("Clique, puis appuie sur la touche ou la combinaison")).clicked() {
                    *rec = Some(idx);
                }
                if ui.add_enabled_ui(!val.is_empty(), |ui| ghost(ui, icons::CLOSE, tr("Désactiver"))).inner.clicked() {
                    val.clear();
                }
            }
        });
        // message sous la ligne
        let line = |ui: &mut egui::Ui, icon: &str, text: &str, color: Color32| {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(icon).color(color));
                ui.label(egui::RichText::new(text).size(13.0).color(color));
            });
        };
        if recording {
            line(ui, icons::INFO, tr("Échap : annuler · Retour arrière : vider"), v.weak_text_color());
        } else if !val.is_empty() && val.parse::<global_hotkey::hotkey::HotKey>().is_err() {
            line(ui, icons::ALERT, tr("Touche non reconnue. Exemples : F7, Pause, Ctrl+Shift+S, Alt+F12."), danger(ui));
        } else if hotkey_taken_elsewhere(&normalize_hotkey(val)) {
            line(ui, icons::ALERT, tr("Déjà pris par un autre programme : ce raccourci ne fonctionnera pas. Choisis-en un autre."), warn(ui));
        } else if lone_typing_key(val) {
            line(ui, icons::ALERT, tr("Touche seule : elle ne pourra plus être tapée dans les autres applications."), warn(ui));
        }
    });
    rows.bgs.push((bg, res.response.rect, if label.is_empty() { 0.0 } else { flash_of(ui, label, res.response.rect) }));
}

/// Champ de recherche en pilule : loupe à gauche, croix pour effacer à droite.
pub(crate) fn search_field(ui: &mut egui::Ui, text: &mut String, hint: &str, width: f32) -> egui::Response {
    let v = ui.visuals().clone();
    let weak = v.weak_text_color();
    egui::Frame::none()
        .fill(v.extreme_bg_color)
        .stroke(v.widgets.inactive.bg_stroke)
        .rounding(19.0)
        .inner_margin(egui::Margin { left: 14.0, right: 6.0, top: 0.0, bottom: 0.0 })
        .show(ui, |ui| {
            ui.set_width(width);
            even_row(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(egui::RichText::new(icons::SEARCH).size(15.0).color(weak));
                // la croix (26), l'espace avant elle (6) et les marges du texte (4) : le champ garde la même largeur
                // quand elle apparaît, sinon tout ce qui suit se décale
                let w = ui.available_width() - if text.is_empty() { 0.0 } else { 36.0 };
                let r = ui.add(egui::TextEdit::singleline(text).frame(false).desired_width(w).margin(vec2(2.0, 10.0)).hint_text(hint));
                if !text.is_empty() {
                    let (cr, c) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
                    let c = c.on_hover_text(tr("Effacer la recherche"));
                    if c.hovered() {
                        ui.painter().circle_filled(cr.center(), 13.0, v.widgets.hovered.weak_bg_fill);
                    }
                    ui.painter().text(cr.center(), Align2::CENTER_CENTER, icons::CLOSE, FontId::proportional(13.0), weak);
                    if c.clicked() {
                        text.clear();
                    }
                }
                r
            })
            .inner
        })
        .inner
}

/// Pastille de filtre : pleine de la couleur d'accent quand elle est active.
pub(crate) fn chip(ui: &mut egui::Ui, on: bool, icon: &str, label: &str) -> egui::Response {
    let acc = accent_of(ui.visuals());
    let text = if icon.is_empty() { label.to_string() } else { ic(icon, label) };
    let rich = if on {
        egui::RichText::new(text).color(on_accent(acc)).family(egui::FontFamily::Name("bold".into()))
    } else {
        egui::RichText::new(text)
    };
    let fill = if on { acc } else { ui.visuals().faint_bg_color };
    ui.add(egui::Button::new(rich).fill(fill).stroke(Stroke::NONE).rounding(17.0).min_size(vec2(0.0, 34.0)))
}

/// Pastille « Favoris » : jaune quand le filtre est actif.
pub(crate) fn fav_chip(ui: &mut egui::Ui, on: bool, label: &str) -> egui::Response {
    let gold = col(251, 191, 36);
    let text = ic(if on { "★" } else { icons::STAR }, label);
    let rich = if on {
        egui::RichText::new(text).color(Color32::from_rgb(28, 22, 8)).family(egui::FontFamily::Name("bold".into()))
    } else {
        egui::RichText::new(text)
    };
    let fill = if on { gold } else { ui.visuals().faint_bg_color };
    ui.add(egui::Button::new(rich).fill(fill).stroke(Stroke::NONE).rounding(17.0).min_size(vec2(0.0, 34.0)))
}

/// Deux groupes sur une même ligne : `left` à gauche, `right` calé au bord droit. Si la place manque,
/// `right` passe sur la ligne suivante. Les largeurs naturelles sont mesurées quand tout tient sur une ligne.
/// Renvoie la place des deux groupes quand ils tiennent sur une seule ligne.
pub(crate) fn split_row(ui: &mut egui::Ui, salt: &str, left: impl FnOnce(&mut egui::Ui), right: impl FnOnce(&mut egui::Ui)) -> Option<(Rect, Rect)> {
    split_row_of(ui, salt, 0.0, left, right)
}

/// Largeurs des deux côtés d'un `split_row`, retenues de la dernière fois (0 s'il n'a pas encore servi).
pub(crate) fn split_widths(ui: &egui::Ui, salt: &str) -> (f32, f32) {
    let id = ui.id().with(("split_row", salt));
    ui.ctx().data(|d| d.get_temp::<(f32, f32, f32)>(id)).map_or((0.0, 0.0), |m| (m.0, m.1))
}

/// Comme `split_row`, sur deux lignes dès que la place est plus petite que `need` : le nombre de lignes
/// reste le même quand le contenu change (un outil qui affiche ses réglages).
pub(crate) fn split_row_of(ui: &mut egui::Ui, salt: &str, need: f32, left: impl FnOnce(&mut egui::Ui), right: impl FnOnce(&mut egui::Ui)) -> Option<(Rect, Rect)> {
    let id = ui.id().with(("split_row", salt));
    let (lw, rw, h) = ui.ctx().data(|d| d.get_temp::<(f32, f32, f32)>(id)).unwrap_or((0.0, 0.0, ui.spacing().interact_size.y));
    let avail = ui.available_width();
    let gap = 16.0;
    if (lw + rw + gap).max(need) <= avail {
        // (les deux côtés à la hauteur du plus haut des deux : tout est centré sur le même axe)
        let (l, r) = row_of(ui, h, false, |ui| {
            let l = row_of(ui, h, false, left).response.rect;
            let sp = ui.spacing().item_spacing.x;
            ui.add_space((avail - l.width() - rw - 2.0 * sp).max(gap - sp));
            let r = row_of(ui, h, false, right).response.rect;
            (l, r)
        })
        .inner;
        let tall = l.height().max(r.height()).max(ui.spacing().interact_size.y);
        if (l.width() - lw).abs() > 0.5 || (r.width() - rw).abs() > 0.5 || (tall - h).abs() > 0.5 {
            ui.ctx().data_mut(|d| d.insert_temp(id, (l.width(), r.width(), tall)));
            ui.ctx().request_repaint();
        }
        Some((l, r))
    } else {
        // deux lignes (les largeurs mémorisées restent celles de la ligne unique)
        row_of(ui, h, true, left);
        row_of(ui, ui.spacing().interact_size.y, true, right);
        None
    }
}

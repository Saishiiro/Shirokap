//! Annotations sur les GIF et les vidéos (mode « Annoter » de l'éditeur) : les mêmes outils que l'éditeur
//! d'annotations des photos, mais chaque annotation reste un objet qu'on peut choisir, déplacer,
//! retoucher ou supprimer, avec le passage où on la voit (une barre sous la frise).

use super::*;
use crate::annot::{line_h, op_bounds, op_color, op_handles, op_hit, op_label, op_move, op_set_color, op_set_handle, op_set_size, op_size, paint_op, shape_row, tool_btn, tool_btn_shape, tools_width, Op, SHAPES, TOOL_H};
use crate::gallery::{form::row_of, ui_kit::ic};
use crate::picker::{color_button, on_accent};

/// Lignes de barres d'annotations sous la frise, leur place toujours prévue (au-delà, une barre de
/// défilement à droite).
pub(super) const LANES_SHOWN: usize = 4;
pub(super) const LANE_H: f32 = 20.0;

/// Durée d'une annotation qu'on vient de poser sur une vidéo (ms).
const NOTE_MS: u32 = 3000;

/// Outils du mode « Annoter ».
#[derive(Clone, Copy, PartialEq)]
pub(super) enum ATool {
    Select,
    Pen,
    Shape,
    Highlight,
    Blur,
    Text,
    Step,
}

/// Ce que fait la souris sur l'image en mode « Annoter ».
pub(super) enum NDrag {
    /// tracer une nouvelle annotation
    New(Op),
    /// déplacer l'annotation : où on l'a attrapée (pixels de la source) et le montage d'avant
    Move(usize, Pos2, Edit),
    /// tirer une poignée de l'annotation, et le montage d'avant
    Handle(usize, usize, Edit),
}

/// Texte en cours de saisie : où (pixels de la source), quelle annotation on modifie (aucune : un
/// nouveau texte) et ce qui est tapé.
pub(super) struct Typing {
    pos: Pos2,
    note: Option<usize>,
    buf: String,
}

impl MediaEdit {
    /// L'annotation qu'on est en train de modifier : elle est dessinée à part, par-dessus l'image.
    pub(super) fn editing_note(&self) -> Option<usize> {
        match (&self.ndrag, &self.typing) {
            (Some(NDrag::Move(i, ..) | NDrag::Handle(i, ..)), _) => Some(*i),
            (_, Some(Typing { note: Some(i), .. })) => Some(*i),
            _ => None,
        }
    }

    pub(super) fn leave_annot(&mut self) {
        self.annot = false;
        (self.nsel, self.ndrag, self.typing) = (None, None, None);
    }

    /// Choisit une annotation (et passe en mode « Annoter ») ; si elle n'est pas visible à la tête de
    /// lecture, la tête de lecture va à son début.
    pub(super) fn select_note(&mut self, i: usize, an: &Media) {
        let Some(n) = self.edit.notes.get(i) else { return };
        let t = an.start[self.cur.min(an.start.len() - 1)];
        if !(n.from <= t && t < n.to) {
            self.cur = an.start.partition_point(|&s| s <= n.from).saturating_sub(1);
        }
        self.nsel = Some(i);
        if !self.annot {
            self.annot = true;
            self.tool = ATool::Select;
        }
        self.playing = false;
        self.show_lane(i);
    }

    /// Fait défiler les lignes de barres pour que celle de l'annotation `i` se voie.
    pub(super) fn show_lane(&mut self, i: usize) {
        let Some(l) = self.edit.notes.get(i).map(|n| n.lane as usize) else { return };
        if l < self.lane_scroll {
            self.lane_scroll = l;
        } else if l >= self.lane_scroll + LANES_SHOWN {
            self.lane_scroll = l + 1 - LANES_SHOWN;
        }
    }

    pub(super) fn delete_note(&mut self) {
        let Some(i) = self.nsel.filter(|&i| i < self.edit.notes.len()) else { return };
        let mut e = self.edit.clone();
        e.remove_note(i);
        self.change(e, "delete-note");
        self.nsel = None;
    }

    /// Ajoute une annotation, devant les autres (en haut des lignes), et la choisit. Dans un GIF, elle se
    /// voit du début à la fin ; dans une vidéo, `NOTE_MS` à partir de l'image affichée.
    fn add_note(&mut self, op: Op, an: &Media) {
        let mut e = self.edit.clone();
        let (from, to) = if self.video {
            // (tout à la fin : un peu avant, pour qu'on ait le temps de la voir)
            let from = an.start[self.cur.min(an.start.len() - 1)].min(an.total.saturating_sub(500));
            (from, from.saturating_add(NOTE_MS).min(an.total))
        } else {
            (0, an.total)
        };
        let i = e.add_note(op, from, to);
        e.notes[i].fade = self.video && self.fade;
        self.change(e, "note");
        self.nsel = Some(i);
        self.lane_scroll = 0;
    }

    /// Lignes de barres d'annotations, et la première montrée.
    pub(super) fn lane_view(&self) -> (usize, usize) {
        let n = self.edit.lane_count() as usize;
        (n, self.lane_scroll.min(n.saturating_sub(LANES_SHOWN)))
    }

    /// Hauteur des barres d'annotations sous la frise : la place de `LANES_SHOWN` lignes, toujours
    /// prévue (rien ne bouge quand on en ajoute une).
    pub(super) fn lanes_height(&self) -> f32 {
        LANES_SHOWN as f32 * LANE_H + 8.0
    }

    /// Rectangle de la barre de chaque annotation visible sous la frise.
    pub(super) fn bar_rects(&self, lanes: Rect, x_of: &dyn Fn(f32) -> f32) -> Vec<(usize, Rect)> {
        let (_, scroll) = self.lane_view();
        self.edit
            .notes
            .iter()
            .enumerate()
            .filter(|(_, n)| (n.lane as usize) >= scroll && (n.lane as usize) < scroll + LANES_SHOWN)
            .map(|(i, n)| (i, self.bar_rect(lanes, x_of, n, lanes.top() + (n.lane as usize - scroll) as f32 * LANE_H)))
            .filter(|(_, r)| r.width() > 0.5)
            .collect()
    }

    /// La barre de l'annotation `n` sur la ligne qui commence à la hauteur `y`.
    fn bar_rect(&self, lanes: Rect, x_of: &dyn Fn(f32) -> f32, n: &Note, y: f32) -> Rect {
        let r = Rect::from_min_max(pos2(x_of(n.from as f32), y + 1.0), pos2(x_of(n.to as f32), y + LANE_H - 3.0));
        Rect::from_min_max(pos2(r.left().max(lanes.left() - 4.0), r.top()), pos2(r.right().min(lanes.right() + 4.0), r.bottom()))
    }

    /// La barre de défilement des lignes (quand elles ne tiennent pas toutes) : le rail et le curseur.
    pub(super) fn lane_scrollbar(&self, lanes: Rect) -> Option<(Rect, Rect)> {
        let (n, scroll) = self.lane_view();
        if n <= LANES_SHOWN {
            return None;
        }
        let rail = Rect::from_min_max(pos2(lanes.right() + 7.0, lanes.top()), pos2(lanes.right() + 14.0, lanes.bottom() - 2.0));
        let h = (rail.height() * LANES_SHOWN as f32 / n as f32).max(14.0);
        let y = rail.top() + (rail.height() - h) * scroll as f32 / (n - LANES_SHOWN) as f32;
        Some((rail, Rect::from_min_size(pos2(rail.left(), y), vec2(rail.width(), h))))
    }

    /// Dessine les lignes et les barres des annotations : icône et nom, la barre choisie pleine de la
    /// couleur d'accent avec ses deux bouts à tirer. Celle qu'on déplace suit la souris : posée sur la
    /// ligne où elle ira, ou entre deux lignes, avec un trait là où une nouvelle ligne s'insérera.
    pub(super) fn draw_bars(&self, ui: &egui::Ui, p: &egui::Painter, lanes: Rect, bars: &[(usize, Rect)], x_of: &dyn Fn(f32) -> f32) {
        if lanes.height() <= 0.0 {
            return;
        }
        let v = ui.visuals();
        let (text, panel) = (v.text_color(), v.panel_fill);
        let acc = accent_of(v);
        let on = on_accent(acc);
        let (n_lanes, scroll) = self.lane_view();
        let p = p.with_clip_rect(lanes.expand2(vec2(6.0, 2.0)));
        // la place des lignes, même vides : un fond à peine marqué ; sans annotation, ce qu'elle accueillera
        p.rect_filled(lanes.expand2(vec2(4.0, 0.0)), 6.0, text.gamma_multiply(0.018));
        if n_lanes == 0 {
            p.text(lanes.center(), Align2::CENTER_CENTER, format!("{}  {}", icons::ANNOTATE, tr("Les annotations apparaîtront ici")), FontId::proportional(12.5), v.weak_text_color());
        }
        // les lignes : une bande discrète chacune, pour voir où poser une barre
        for k in 0..n_lanes.min(LANES_SHOWN) {
            let y = lanes.top() + k as f32 * LANE_H;
            let band = Rect::from_min_max(pos2(lanes.left() - 4.0, y), pos2(lanes.right() + 4.0, y + LANE_H - 2.0));
            p.rect_filled(band, 5.0, text.gamma_multiply(if (k + scroll) % 2 == 0 { 0.045 } else { 0.025 }));
        }
        let moving = self.bar_drop.filter(|d| d.0 < self.edit.notes.len() && matches!(self.drag, Some(Drag::Bar(..))));
        let draw = |p: &egui::Painter, i: usize, r: Rect, floating: bool| {
            let sel = Some(i) == self.nsel;
            let (fill, fg) = if sel { (acc, on) } else { (text.gamma_multiply(0.16), text) };
            if floating {
                // au-dessus de tout : une ombre, et le fond opaque
                p.rect_filled(r.translate(vec2(0.0, 2.0)), 5.0, Color32::from_black_alpha(60));
                p.rect_filled(r, 5.0, panel);
            }
            p.rect_filled(r, 5.0, fill);
            if !sel || contrast(acc, panel) < 3.0 {
                p.rect_stroke(r, 5.0, Stroke::new(1.0_f32, text.gamma_multiply(if sel { 0.9 } else { 0.4 })));
            }
            let (icon, name) = op_label(&self.edit.notes[i].op);
            let inner = r.shrink2(vec2(if sel { 9.0 } else { 6.0 }, 0.0));
            // (l'icône du fondu à la fin, s'il y en a un)
            let fade = if self.edit.notes[i].fade { format!("  {}", icons::FADE) } else { String::new() };
            let g = p.layout_no_wrap(format!("{icon}  {name}{fade}"), FontId::proportional(11.5), fg);
            p.with_clip_rect(inner.intersect(p.clip_rect())).galley(pos2(inner.left(), r.center().y - g.size().y / 2.0), g, fg);
            if sel {
                // les deux bouts à tirer
                for x in [r.left() + 3.0, r.right() - 3.0] {
                    p.line_segment([pos2(x, r.top() + 4.0), pos2(x, r.bottom() - 4.0)], Stroke::new(2.0_f32, on));
                }
            }
        };
        for &(i, r) in bars {
            if !moving.is_some_and(|m| m.0 == i) {
                draw(&p, i, r, false);
            }
        }
        if let Some((i, d, top)) = moving {
            let n = &self.edit.notes[i];
            let row_y = |l: u32| lanes.top() + (l as f32 - scroll as f32) * LANE_H;
            // au-dessus du reste de l'éditeur : elle peut sortir des lignes (une nouvelle ligne en bas)
            let fg = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, ui.id().with("gif_bar_drag")));
            let fg = fg.with_clip_rect(Rect::from_x_y_ranges(lanes.left() - 22.0..=lanes.right() + 6.0, lanes.top() - 60.0..=lanes.bottom() + 60.0));
            match d {
                crate::montage::LaneDrop::On(l) => {
                    let r = self.bar_rect(lanes, x_of, n, row_y(l));
                    if lanes.expand(2.0).contains_rect(r) {
                        draw(&p, i, r, false);
                    } else {
                        draw(&fg, i, self.bar_rect(lanes, x_of, n, top - 1.0), true);
                    }
                }
                crate::montage::LaneDrop::Insert(l) => {
                    // le trait où la nouvelle ligne s'insère, sur toute la largeur, avec un « + » au début
                    let y = row_y(l) - 1.0;
                    let x0 = lanes.left() - 12.0;
                    fg.line_segment([pos2(x0, y), pos2(lanes.right() + 4.0, y)], Stroke::new(2.0_f32, acc));
                    fg.circle_filled(pos2(x0, y), 7.0, acc);
                    fg.text(pos2(x0, y), Align2::CENTER_CENTER, icons::PLUS, FontId::proportional(10.0), on);
                    draw(&fg, i, self.bar_rect(lanes, x_of, n, top - 1.0), true);
                }
            }
        }
        if let Some((rail, thumb)) = self.lane_scrollbar(lanes) {
            // plus de lignes qu'il n'en tient : la barre de défilement (à tirer, ou la molette)
            let p = ui.painter();
            p.rect_filled(rail, 3.5, text.gamma_multiply(0.10));
            p.rect_filled(thumb, 3.5, text.gamma_multiply(if matches!(self.drag, Some(Drag::Scroll(_))) { 0.75 } else { 0.5 }));
        }
    }

    /// Barre du haut en mode « Annoter » : Terminé, les outils (avec leur nom s'il y a la place, sinon le
    /// choisi seulement), la couleur et la taille (celles de l'annotation choisie, sinon de l'outil),
    /// Supprimer.
    pub(super) fn annot_tools(&mut self, ui: &mut egui::Ui, aside: f32) {
        if accent_pill(ui, icons::CHECK, tr("Terminé")).on_hover_text(tr("Revenir au montage (Échap)")).clicked() {
            self.leave_annot();
            return;
        }
        let (names, picked, long_speed) = self.annot_room(ui, aside);
        let inset = ui.visuals().extreme_bg_color;
        egui::Frame::none().fill(inset).rounding(21.0).inner_margin(egui::Margin::same(4.0)).show(ui, |ui| {
            row_of(ui, TOOL_H, false, |ui| {
                ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
                let mut tool = |ui: &mut egui::Ui, t: ATool, icon: &str, name: &str, tip: &str| {
                    let on = self.tool == t;
                    let r = tool_btn(ui, on, icon, if (on && picked) || names { name } else { "" }, false);
                    // l'info-bulle seulement si elle dit plus que le nom déjà affiché
                    let r = if names && tip == name { r } else { r.on_hover_text(tip) };
                    if r.clicked() {
                        self.tool = t;
                        if t != ATool::Select {
                            self.nsel = None;
                        }
                    }
                };
                tool(ui, ATool::Select, icons::SELECT, tr("Choisir"), tr("Choisir une annotation pour la déplacer ou la modifier (double-clic sur un texte : le modifier)"));
                tool(ui, ATool::Pen, icons::PEN, tr("Stylo"), tr("Stylo"));
                // formes : une liste, comme l'éditeur d'annotations
                let on = self.tool == ATool::Shape;
                let cur = SHAPES.iter().find(|s| s.0 == self.shape).map(|s| tr(s.1)).unwrap_or(tr("Flèche"));
                let sr = tool_btn_shape(ui, on, icons::SHAPES, if (on && picked) || names { tr("Formes") } else { "" }, true, on.then_some(self.shape));
                let sr = if on { sr.on_hover_text(trf("Formes : {0}", &[&cur])) } else if names { sr } else { sr.on_hover_text(tr("Formes")) };
                let pop = ui.make_persistent_id("gif_shapes_popup");
                if sr.clicked() {
                    ui.memory_mut(|m| m.toggle_popup(pop));
                }
                egui::popup::popup_below_widget(ui, pop, &sr, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let w = SHAPES.iter().map(|s| ui.painter().layout_no_wrap(tr(s.1).to_string(), FontId::proportional(14.5), Color32::PLACEHOLDER).size().x).fold(0.0_f32, f32::max) + 92.0;
                    let w = w.max(200.0);
                    ui.set_min_width(w);
                    for (k, name) in SHAPES {
                        if shape_row(ui, w, self.tool == ATool::Shape && self.shape == k, k, tr(name)).clicked() {
                            self.shape = k;
                            self.tool = ATool::Shape;
                            self.nsel = None;
                        }
                    }
                });
                let mut tool = |ui: &mut egui::Ui, t: ATool, icon: &str, name: &str| {
                    let on = self.tool == t;
                    let r = tool_btn(ui, on, icon, if (on && picked) || names { name } else { "" }, false);
                    let r = if names { r } else { r.on_hover_text(name) };
                    if r.clicked() {
                        self.tool = t;
                        self.nsel = None;
                    }
                };
                tool(ui, ATool::Highlight, icons::HIGHLIGHT, tr("Surligneur"));
                tool(ui, ATool::Blur, icons::BLUR, tr("Flou"));
                tool(ui, ATool::Text, icons::TEXT, tr("Texte"));
                tool(ui, ATool::Step, icons::STEP, tr("Étape n°"));
            });
        });
        // couleur et taille : celles de l'annotation choisie (les changer la modifie), sinon de l'outil
        let note = self.nsel.and_then(|i| self.edit.notes.get(i)).map(|n| n.op.clone());
        let shows_col = match &note {
            Some(op) => op_color(op).is_some(),
            None => !matches!(self.tool, ATool::Blur | ATool::Select),
        };
        if shows_col {
            let mut c = note.as_ref().and_then(op_color).unwrap_or(self.col);
            if color_button(ui, "gif_annot", &mut c) {
                self.col = c;
                if let Some(i) = self.nsel {
                    let mut e = self.edit.clone();
                    op_set_color(&mut e.notes[i].op, c);
                    self.change(e, "style");
                }
            }
        }
        let size = match &note {
            Some(op) => op_size(op),
            None => match self.tool {
                ATool::Text | ATool::Step => Some((self.tsize, true)),
                ATool::Pen => Some((self.width, false)),
                ATool::Shape if !matches!(self.shape, ShapeKind::RectFill | ShapeKind::EllipseFill) => Some((self.width, false)),
                _ => None,
            },
        };
        if let Some((mut v, is_text)) = size {
            let (range, tip) = if is_text { (10.0..=160.0, tr("Taille")) } else { (1.0..=30.0, tr("Épaisseur")) };
            ui.spacing_mut().slider_width = 80.0;
            let r = ui.add(egui::Slider::new(&mut v, range).show_value(false)).on_hover_text(format!("{tip} · {v:.0}"));
            if r.changed() {
                let v = v.round();
                if is_text {
                    self.tsize = v;
                } else {
                    self.width = v;
                }
                if let Some(i) = self.nsel {
                    let mut e = self.edit.clone();
                    op_set_size(&mut e.notes[i].op, v);
                    self.change(e, "style");
                }
            }
        }
        // vidéo : apparaître et disparaître en fondu (l'annotation choisie, sinon les prochaines) ; pas un
        // flou, qui laisserait voir ce qu'il cache
        let fades = match &note {
            Some(op) => !matches!(op, Op::Blur { .. }),
            None => !matches!(self.tool, ATool::Blur | ATool::Select),
        };
        if self.video && fades {
            let on = self.nsel.and_then(|i| self.edit.notes.get(i)).map_or(self.fade, |n| n.fade);
            let tip = if on { tr("Fondu activé : l'annotation apparaît et disparaît en douceur") } else { tr("Fondu : faire apparaître et disparaître l'annotation en douceur") };
            if tool_btn(ui, on, icons::FADE, if names { tr("Fondu") } else { "" }, false).on_hover_text(tip).clicked() {
                self.fade = !on;
                if let Some(i) = self.nsel {
                    let mut e = self.edit.clone();
                    e.notes[i].fade = !on;
                    self.change(e, "fade");
                }
            }
        }
        if self.nsel.is_some() && icon_pill(ui, icons::TRASH, true).on_hover_text(tr("Enlever l'annotation choisie (Suppr)")).clicked() {
            self.delete_note();
        }
        // la vitesse du fichier enregistré, à part des outils
        ui.separator();
        self.out_speed(ui, long_speed);
    }

    /// La place dans la barre du mode « Annoter » : tous les outils avec leur nom ? au moins celui qui est
    /// choisi ? la vitesse finale en toutes lettres ? Calculé pour la barre la plus longue : rien ne change
    /// quand on passe d'un outil à l'autre.
    /// `aside` : la place des boutons de droite (Enregistrer…), s'ils sont sur la même ligne.
    fn annot_room(&self, ui: &egui::Ui, aside: f32) -> (bool, bool, bool) {
        let free = ui.available_width() - aside;
        let names = self.tools_need(ui, true, true, false) <= free;
        let picked = names || self.tools_need(ui, false, true, false) <= free;
        (names, picked, self.tools_need(ui, names, picked, true) <= free)
    }

    /// Largeur de la barre « Annoter » la plus courte qui montre tout (les outils en icônes) ; `right` :
    /// celle de ses boutons de droite, les mêmes que pour le montage.
    pub(super) fn annot_width(&self, ui: &egui::Ui, right: f32) -> f32 {
        // « Terminé » : son texte, en gras, et ses marges
        let done = ui.painter().layout_no_wrap(ic(icons::CHECK, tr("Terminé")), FontId::new(14.5, egui::FontFamily::Name("bold".into())), Color32::PLACEHOLDER).size().x + 40.0;
        done + self.tools_need(ui, false, false, false) + right.max(290.0) + 16.0
    }

    /// Largeur des outils d'annotation et de leurs réglages (couleur, taille, fondu, corbeille et vitesse
    /// finale), tous affichés : les outils avec leur nom (`names`), ou seulement celui de l'outil choisi
    /// (`picked`), et la vitesse en toutes lettres (`long`).
    fn tools_need(&self, ui: &egui::Ui, names: bool, picked: bool, long: bool) -> f32 {
        let tools = [
            (icons::SELECT, tr("Choisir"), false),
            (icons::PEN, tr("Stylo"), false),
            (icons::SHAPES, tr("Formes"), true),
            (icons::HIGHLIGHT, tr("Surligneur"), false),
            (icons::BLUR, tr("Flou"), false),
            (icons::TEXT, tr("Texte"), false),
            (icons::STEP, tr("Étape n°"), false),
        ];
        // couleur (46), curseur (80), corbeille (44), séparateur et espaces (48)
        const REST: f32 = 46.0 + 80.0 + 44.0 + 48.0;
        let fade = if self.video { tools_width(ui, &[(icons::FADE, tr("Fondu"), false)], names) } else { 0.0 };
        // le seul nom affiché est celui de l'outil choisi : la place du plus long
        let one = |t: &(&str, &str, bool)| tools_width(ui, &[*t], true) - tools_width(ui, &[*t], false);
        let picked = if picked && !names { tools.iter().map(one).fold(0.0, f32::max) } else { 0.0 };
        tools_width(ui, &tools, names) + picked + fade + self.speed_label(ui, long).1 + REST
    }

    /// Le texte du bouton de la vitesse finale et sa largeur, en entier ou en abrégé (l'icône et la valeur).
    fn speed_label(&self, ui: &egui::Ui, long: bool) -> (String, f32) {
        let n = trim_num(self.edit.speed);
        let t = if long { format!("{}  {} ×{n}", icons::SPEED, tr("Vitesse finale")) } else { format!("{}  ×{n}", icons::SPEED) };
        let w = ui.painter().layout_no_wrap(t.clone(), egui::TextStyle::Button.resolve(ui.style()), Color32::PLACEHOLDER).size().x + 64.0;
        (t, w)
    }

    /// La vitesse du fichier enregistré (mode « Annoter ») : curseur et valeur précise. Celle de la lecture dans l'éditeur est à part (le bouton ×1 à
    /// côté du temps) et ne change pas le fichier.
    fn out_speed(&mut self, ui: &mut egui::Ui, long: bool) {
        let sp = self.speed_label(ui, long).0;
        let tip = tr("Vitesse finale : celle du fichier enregistré");
        let r = dropdown(ui, &sp, self.edit.speed != 1.0, |ui| {
            ui.set_min_width(280.0);
            ui.set_max_width(300.0);
            ui.label(egui::RichText::new(tr("Vitesse finale")).strong());
            let mut v = self.edit.speed;
            ui.horizontal(|ui| {
                ui.add(egui::Slider::new(&mut v, SPEED_MIN..=SPEED_MAX).logarithmic(true).show_value(false));
                number(ui, egui::DragValue::new(&mut v).range(SPEED_MIN..=SPEED_MAX).speed(0.01).fixed_decimals(2).prefix("×"), "×4.00");
            });
            if ui.add_enabled(v != 1.0, egui::Button::new("×1")).on_hover_text(tr("Vitesse normale")).clicked() {
                v = 1.0;
            }
            ui.add_space(4.0);
            // (aligné à gauche : dans la liste, le texte serait étiré sur toute la largeur)
            ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                ui.add(egui::Label::new(egui::RichText::new(tr("Change la durée du fichier enregistré, et l'aperçu passe à cette vitesse. La vitesse de lecture, en bas à côté du temps, change seulement l'aperçu : il suit la dernière des deux que tu as réglée.")).size(12.0).color(ui.visuals().weak_text_color())).wrap());
                // vidéo : le son garde sa hauteur, mais devient haché aux vitesses fortes
                if self.video {
                    ui.add_space(4.0);
                    let far = !(0.5..=2.0).contains(&v);
                    let c = if far { ui.visuals().warn_fg_color } else { ui.visuals().weak_text_color() };
                    let t = format!("{}  {}", if far { icons::ALERT } else { icons::VOLUME_1 }, tr("Le son garde sa hauteur (pas de voix aiguë ni grave). Au-delà de ×2 ou en dessous de ×0,5, il devient haché."));
                    ui.add(egui::Label::new(egui::RichText::new(t).size(12.0).color(c)).wrap());
                }
            });
            if (v - self.edit.speed).abs() > 1e-4 {
                let mut e = self.edit.clone();
                e.speed = (v * 100.0).round() / 100.0;
                self.change(e, "speed");
            }
        });
        r.on_hover_text(tip);
    }

    /// Mode « Annoter », sur l'image : tracer, choisir, déplacer et retoucher les annotations, saisir un
    /// texte. `r` : où l'image est dessinée, `s` : son échelle, `off` : coin haut-gauche de la partie
    /// affichée (pixels de la source, s'il y a un recadrage).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn notes_ui(&mut self, ui: &mut egui::Ui, an: &Media, resp: &egui::Response, area: Rect, r: Rect, s: f32, off: Pos2) {
        let ctx = ui.ctx().clone();
        let to_src = |p: Pos2| off + (p - r.min) / s;
        let o = r.min - off.to_vec2() * s; // à l'écran : o + q × s
        let to_scr = |q: Pos2| o + q.to_vec2() * s;
        let t = an.start[self.cur.min(an.start.len() - 1)];
        let tol = 6.0 / s;
        let visible = |n: &Note| n.from <= t && t < n.to;
        // annotation sous la souris (la plus au-dessus), poignée de l'annotation choisie sous la souris
        let hit = |e: &Edit, q: Pos2| e.notes.iter().enumerate().filter(|(_, n)| visible(n) && op_hit(&n.op, q, tol)).min_by_key(|(_, n)| n.lane).map(|(i, _)| i);
        let grip = |e: &Edit, sel: Option<usize>, q: Pos2| -> Option<(usize, usize)> {
            let i = sel?;
            let n = e.notes.get(i).filter(|n| visible(n))?;
            op_handles(&n.op).iter().position(|h| h.distance(q) <= 9.0 / s).map(|h| (i, h))
        };
        let (pressed, down, ptr, dbl) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.interact_pos(), i.pointer.button_double_clicked(egui::PointerButton::Primary)));
        let on_img = |p: Pos2| r.contains(p) && area.contains(p);

        // ----- appui : tracer, choisir, attraper -----
        if pressed && resp.hovered() && (self.typing.is_some() || ptr.is_some_and(|p| !on_img(p))) {
            // à côté de l'image, ou n'importe où pendant la saisie d'un texte : comme un clic dans le vide
            self.click_away(an);
        } else if pressed && resp.hovered() {
            if let Some(p) = ptr.filter(|&p| on_img(p)) {
                let q = to_src(p);
                self.playing = false;
                let (col, w) = (self.col, self.width);
                match self.tool {
                    // une poignée de l'annotation choisie s'attrape avec n'importe quel outil (retoucher une
                    // flèche juste après l'avoir tracée)
                    _ if grip(&self.edit, self.nsel, q).is_some() => {
                        if let Some((i, h)) = grip(&self.edit, self.nsel, q) {
                            self.ndrag = Some(NDrag::Handle(i, h, self.edit.clone()));
                        }
                    }
                    ATool::Select => {
                        if let Some(i) = hit(&self.edit, q) {
                            self.nsel = Some(i);
                            self.ndrag = Some(NDrag::Move(i, q, self.edit.clone()));
                        } else {
                            self.nsel = None;
                        }
                    }
                    ATool::Pen => self.ndrag = Some(NDrag::New(Op::Pen { pts: vec![q], col, w })),
                    ATool::Shape => self.ndrag = Some(NDrag::New(Op::Shape { kind: self.shape, a: q, b: q, col, w })),
                    ATool::Highlight => self.ndrag = Some(NDrag::New(Op::Highlight { a: q, b: q, col })),
                    ATool::Blur => self.ndrag = Some(NDrag::New(Op::Blur { a: q, b: q })),
                    ATool::Text => self.typing = Some(Typing { pos: q, note: None, buf: String::new() }),
                    ATool::Step => {
                        let n = self.edit.notes.iter().filter(|n| matches!(n.op, Op::Step { .. })).count() as u32 + 1;
                        self.add_note(Op::Step { pos: q, n, col, size: self.tsize }, an);
                    }
                }
            }
        }
        // double-clic sur un texte (outil Choisir) : le modifier
        if dbl && self.tool == ATool::Select && self.typing.is_none() {
            if let Some(q) = ptr.filter(|&p| on_img(p)).map(to_src) {
                if let Some(i) = hit(&self.edit, q) {
                    if let Op::Text { pos, text, .. } = &self.edit.notes[i].op {
                        self.typing = Some(Typing { pos: *pos, note: Some(i), buf: text.clone() });
                        (self.nsel, self.ndrag) = (Some(i), None);
                    }
                }
            }
        }
        // ----- glisser -----
        if down {
            if let Some(q) = ptr.map(to_src) {
                match &mut self.ndrag {
                    Some(NDrag::New(Op::Pen { pts, .. })) => {
                        if pts.last().is_none_or(|l| l.distance(q) >= 0.5) {
                            pts.push(q);
                        }
                    }
                    Some(NDrag::New(Op::Shape { b, .. } | Op::Highlight { b, .. } | Op::Blur { b, .. })) => *b = q,
                    Some(NDrag::Move(i, start, before)) => {
                        let (i, d) = (*i, q - *start);
                        let mut op = before.notes[i].op.clone();
                        op_move(&mut op, d);
                        self.edit.notes[i].op = op;
                    }
                    Some(NDrag::Handle(i, h, before)) => {
                        let (i, h) = (*i, *h);
                        let mut op = before.notes[i].op.clone();
                        op_set_handle(&mut op, h, q);
                        self.edit.notes[i].op = op;
                    }
                    _ => {}
                }
            }
        } else {
            // ----- relâché : ajouter l'annotation tracée, ou valider le déplacement (une étape à annuler) -----
            match self.ndrag.take() {
                Some(NDrag::New(op)) => {
                    // une forme minuscule (simple clic) est ignorée ; un clic au stylo fait un point
                    let tiny = match &op {
                        Op::Shape { a, b, .. } | Op::Highlight { a, b, .. } | Op::Blur { a, b } => a.distance(*b) * s < 4.0,
                        _ => false,
                    };
                    if tiny {
                        self.nsel = None; // simple clic sans tracer : plus rien de choisi
                    } else {
                        self.add_note(op, an);
                    }
                }
                Some(NDrag::Move(_, _, before) | NDrag::Handle(_, _, before)) if before != self.edit => self.hist.commit(&before, "move"),
                _ => {}
            }
        }

        // ----- dessin : l'annotation qu'on trace ou modifie, le cadre et les poignées de la choisie -----
        let p = ui.painter_at(area);
        match &self.ndrag {
            Some(NDrag::New(op)) => paint_op(&p, op, o, s),
            Some(NDrag::Move(i, ..) | NDrag::Handle(i, ..)) => {
                if let Some(n) = self.edit.notes.get(*i) {
                    paint_op(&p, &n.op, o, s);
                }
            }
            None => {}
        }
        if let Some(n) = self.nsel.and_then(|i| self.edit.notes.get(i)).filter(|n| visible(n) && self.typing.is_none() && !self.playing) {
            let b = op_bounds(&n.op);
            let rr = Rect::from_min_max(to_scr(b.min), to_scr(b.max)).expand(4.0);
            p.rect_stroke(rr, 3.0, Stroke::new(3.0_f32, Color32::from_black_alpha(150)));
            p.rect_stroke(rr, 3.0, Stroke::new(1.5_f32, Color32::WHITE));
            for h in op_handles(&n.op) {
                let hr = Rect::from_center_size(to_scr(h), vec2(10.0, 10.0));
                p.rect_filled(hr, 2.0, Color32::WHITE);
                p.rect_stroke(hr, 2.0, Stroke::new(1.5_f32, Color32::from_black_alpha(200)));
            }
        }

        // ----- curseur -----
        if let Some(pp) = resp.hover_pos().filter(|&p| on_img(p)) {
            let q = to_src(pp);
            let icon = match self.tool {
                _ if matches!(self.ndrag, Some(NDrag::Move(..))) => CursorIcon::Grabbing,
                _ if grip(&self.edit, self.nsel, q).is_some() || matches!(self.ndrag, Some(NDrag::Handle(..))) => CursorIcon::Crosshair,
                ATool::Select if hit(&self.edit, q).is_some() => CursorIcon::Grab,
                ATool::Select => CursorIcon::Default,
                ATool::Text => CursorIcon::Text,
                _ => CursorIcon::Crosshair,
            };
            ctx.set_cursor_icon(icon);
        }

        // ----- saisie d'un texte : aperçu sur l'image et champ flottant juste dessous -----
        if let Some(ty) = &mut self.typing {
            let (col, size) = match ty.note.and_then(|i| self.edit.notes.get(i)).map(|n| &n.op) {
                Some(Op::Text { col, size, .. }) => (*col, *size),
                _ => (self.col, self.tsize),
            };
            paint_op(&p, &Op::Text { pos: ty.pos, text: ty.buf.clone(), col, size }, o, s);
            let at = to_scr(ty.pos);
            p.circle_filled(at, 3.0, Color32::WHITE);
            let below = pos2(at.x, at.y + (line_h(size) * s).max(18.0) + 6.0);
            let (mut ok, mut cancel) = (false, false);
            egui::Area::new(egui::Id::new("gif_text_input")).order(egui::Order::Foreground).fixed_pos(below).show(&ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let te = ui.add(egui::TextEdit::singleline(&mut ty.buf).desired_width(240.0).hint_text(tr("Texte")).margin(vec2(10.0, 7.0)));
                        // Entrée valide (le champ n'a qu'une ligne) ; sinon le champ garde la main
                        if ui.input(|i| i.key_pressed(Key::Enter)) {
                            ok = true;
                        } else {
                            te.request_focus();
                        }
                        if ui.input(|i| i.key_pressed(Key::Escape)) {
                            cancel = true;
                        }
                        if accent_pill(ui, icons::CHECK, tr("Ajouter")).clicked() {
                            ok = true;
                        }
                        if ghost(ui, "", tr("Annuler")).clicked() {
                            cancel = true;
                        }
                    });
                });
            });
            if ok {
                self.finish_typing(an);
            } else if cancel {
                self.typing = None;
            }
        }
    }

    /// Valide le texte en cours de saisie : un nouveau texte, ou le texte modifié (vide : il est enlevé).
    pub(super) fn finish_typing(&mut self, an: &Media) {
        let Some(Typing { pos, note, buf }) = self.typing.take() else { return };
        let text = buf.trim_end().to_string();
        match note {
            None if !text.trim().is_empty() => {
                let (col, size) = (self.col, self.tsize);
                self.add_note(Op::Text { pos, text, col, size }, an);
            }
            Some(i) if i < self.edit.notes.len() => {
                let mut e = self.edit.clone();
                if text.trim().is_empty() {
                    e.remove_note(i);
                    self.nsel = None;
                } else if let Op::Text { text: t, .. } = &mut e.notes[i].op {
                    *t = text;
                }
                self.change(e, "text");
            }
            _ => {}
        }
    }

    /// Clic dans le vide, comme dans une application classique : le texte en cours est validé, et plus
    /// rien n'est choisi (ni annotation, ni morceau de la frise).
    pub(super) fn click_away(&mut self, an: &Media) {
        self.finish_typing(an);
        self.nsel = None;
        self.sel = None;
    }
}

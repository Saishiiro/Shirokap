//! Annotations sur les GIF et les vidéos (mode « Annoter » de l'éditeur) : les mêmes outils que l'éditeur
//! d'annotations des photos, mais chaque annotation reste un objet qu'on peut choisir, déplacer,
//! retoucher ou supprimer, avec le passage où on la voit (une barre sous la frise).

use super::*;
use crate::annot::{op_bounds, op_color, op_handles, op_hit, op_label, op_move, op_set_color, op_set_handle, op_set_size, op_size, paint_op, shape_row, tool_btn, Op, SHAPES};
use crate::picker::{color_button, on_accent};

/// Lignes de barres d'annotations visibles sous la frise (au-delà, elles défilent à la molette).
pub(super) const LANES_SHOWN: usize = 4;
const LANE_H: f32 = 20.0;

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
    }

    pub(super) fn delete_note(&mut self) {
        let Some(i) = self.nsel.filter(|&i| i < self.edit.notes.len()) else { return };
        let mut e = self.edit.clone();
        e.notes.remove(i);
        self.change(e, "delete-note");
        self.nsel = None;
    }

    /// Ajoute une annotation, visible sur tout le GIF, et la choisit.
    fn add_note(&mut self, op: Op, total: u32) {
        let mut e = self.edit.clone();
        e.notes.push(Note { op, from: 0, to: total });
        self.change(e, "note");
        self.nsel = Some(self.edit.notes.len() - 1);
    }

    /// Ligne de chaque annotation sous la frise (la première où elle ne chevauche aucune autre dans le
    /// temps), et le nombre de lignes.
    pub(super) fn lanes(&self) -> (Vec<usize>, usize) {
        let mut rows: Vec<Vec<(u32, u32)>> = Vec::new();
        let mut lane_of = Vec::with_capacity(self.edit.notes.len());
        for n in &self.edit.notes {
            let l = (0..=rows.len()).find(|&l| l == rows.len() || rows[l].iter().all(|&(a, b)| n.to <= a || n.from >= b)).unwrap_or(0);
            if l == rows.len() {
                rows.push(Vec::new());
            }
            rows[l].push((n.from, n.to));
            lane_of.push(l);
        }
        (lane_of, rows.len())
    }

    /// Hauteur des barres d'annotations sous la frise (rien s'il n'y a pas d'annotation).
    pub(super) fn lanes_height(&self) -> f32 {
        let n = self.lanes().1.min(LANES_SHOWN);
        if n == 0 {
            0.0
        } else {
            n as f32 * LANE_H + 8.0
        }
    }

    /// Rectangle de la barre de chaque annotation visible sous la frise.
    pub(super) fn bar_rects(&self, lanes: Rect, x_of: &dyn Fn(f32) -> f32) -> Vec<(usize, Rect)> {
        let (lane_of, n) = self.lanes();
        let scroll = self.lane_scroll.min(n.saturating_sub(LANES_SHOWN));
        self.edit
            .notes
            .iter()
            .enumerate()
            .filter(|(i, _)| lane_of[*i] >= scroll && lane_of[*i] < scroll + LANES_SHOWN)
            .map(|(i, n)| {
                let y = lanes.top() + (lane_of[i] - scroll) as f32 * LANE_H;
                let r = Rect::from_min_max(pos2(x_of(n.from as f32), y + 1.0), pos2(x_of(n.to as f32), y + LANE_H - 3.0));
                (i, Rect::from_min_max(pos2(r.left().max(lanes.left() - 4.0), r.top()), pos2(r.right().min(lanes.right() + 4.0), r.bottom())))
            })
            .filter(|(_, r)| r.width() > 0.5)
            .collect()
    }

    /// Dessine les barres des annotations : icône et nom, la barre choisie pleine de la couleur d'accent
    /// avec ses deux bouts à tirer.
    pub(super) fn draw_bars(&self, ui: &egui::Ui, p: &egui::Painter, lanes: Rect, bars: &[(usize, Rect)]) {
        if lanes.height() <= 0.0 {
            return;
        }
        let v = ui.visuals();
        let (text, panel) = (v.text_color(), v.panel_fill);
        let acc = accent_of(v);
        let on = on_accent(acc);
        let p = p.with_clip_rect(lanes.expand2(vec2(6.0, 2.0)));
        for &(i, r) in bars {
            let sel = Some(i) == self.nsel;
            let (fill, fg) = if sel { (acc, on) } else { (text.gamma_multiply(0.16), text) };
            p.rect_filled(r, 5.0, fill);
            if !sel || contrast(acc, panel) < 3.0 {
                p.rect_stroke(r, 5.0, Stroke::new(1.0_f32, text.gamma_multiply(if sel { 0.9 } else { 0.4 })));
            }
            let (icon, name) = op_label(&self.edit.notes[i].op);
            let inner = r.shrink2(vec2(if sel { 9.0 } else { 6.0 }, 0.0));
            let g = p.layout_no_wrap(format!("{icon}  {name}"), FontId::proportional(11.5), fg);
            p.with_clip_rect(inner.intersect(lanes.expand2(vec2(6.0, 2.0)))).galley(pos2(inner.left(), r.center().y - g.size().y / 2.0), g, fg);
            if sel {
                // les deux bouts à tirer
                for x in [r.left() + 3.0, r.right() - 3.0] {
                    p.line_segment([pos2(x, r.top() + 4.0), pos2(x, r.bottom() - 4.0)], Stroke::new(2.0_f32, on));
                }
            }
        }
        if self.lanes().1 > LANES_SHOWN {
            // plus de lignes qu'il n'en tient : petit repère à droite (molette pour faire défiler)
            let n = self.lanes().1 as f32;
            let s = self.lane_scroll as f32;
            let h = lanes.height();
            let bar = Rect::from_min_max(pos2(lanes.right() + 8.0, lanes.top() + h * s / n), pos2(lanes.right() + 11.0, lanes.top() + h * (s + LANES_SHOWN as f32) / n));
            p.rect_filled(bar, 1.5, text.gamma_multiply(0.4));
        }
    }

    /// Barre du haut en mode « Annoter » : Terminé, les outils (le choisi avec son nom, les autres en
    /// icône), la couleur et la taille (celles de l'annotation choisie, sinon de l'outil), Supprimer.
    pub(super) fn annot_tools(&mut self, ui: &mut egui::Ui) {
        if accent_pill(ui, icons::CHECK, tr("Terminé")).on_hover_text(tr("Revenir au montage (Échap)")).clicked() {
            self.leave_annot();
            return;
        }
        let inset = ui.visuals().extreme_bg_color;
        egui::Frame::none().fill(inset).rounding(21.0).inner_margin(egui::Margin::same(4.0)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
                let mut tool = |ui: &mut egui::Ui, t: ATool, icon: &str, name: &str, tip: &str| {
                    let on = self.tool == t;
                    if tool_btn(ui, on, icon, if on { name } else { "" }, false).on_hover_text(tip).clicked() {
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
                let sr = tool_btn(ui, on, icons::SHAPES, if on { cur } else { "" }, true).on_hover_text(tr("Formes"));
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
                    if tool_btn(ui, on, icon, if on { name } else { "" }, false).on_hover_text(name).clicked() {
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
        if self.nsel.is_some() && icon_pill(ui, icons::TRASH, true).on_hover_text(tr("Enlever l'annotation choisie (Suppr)")).clicked() {
            self.delete_note();
        }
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
        let hit = |e: &Edit, q: Pos2| e.notes.iter().enumerate().rev().find(|(_, n)| visible(n) && op_hit(&n.op, q, tol)).map(|(i, _)| i);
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
            self.click_away(an.total);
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
                        self.add_note(Op::Step { pos: q, n, col, size: self.tsize }, an.total);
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
                        self.add_note(op, an.total);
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
            let below = pos2(at.x, at.y + (size * s * 1.25).max(18.0) + 6.0);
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
                self.finish_typing(an.total);
            } else if cancel {
                self.typing = None;
            }
        }
    }

    /// Valide le texte en cours de saisie : un nouveau texte, ou le texte modifié (vide : il est enlevé).
    pub(super) fn finish_typing(&mut self, total: u32) {
        let Some(Typing { pos, note, buf }) = self.typing.take() else { return };
        let text = buf.trim_end().to_string();
        match note {
            None if !text.trim().is_empty() => {
                let (col, size) = (self.col, self.tsize);
                self.add_note(Op::Text { pos, text, col, size }, total);
            }
            Some(i) if i < self.edit.notes.len() => {
                let mut e = self.edit.clone();
                if text.trim().is_empty() {
                    e.notes.remove(i);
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
    pub(super) fn click_away(&mut self, total: u32) {
        self.finish_typing(total);
        self.nsel = None;
        self.sel = None;
    }
}

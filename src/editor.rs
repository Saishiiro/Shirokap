use crate::common::*;
use crate::i18n::*;
use crate::icons;
use crate::annot::*;
use crate::picker::{color_button, on_accent};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Key, Pos2, Rect, Sense, Stroke};
use image::RgbaImage;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};


#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Pen,
    Shape,
    Highlight,
    Blur,
    Text,
    Step,
    Eraser,
    Crop,
}

pub enum Exit {
    None,
    Close,
    Saved(PathBuf),
}

/// Ce qui s'ouvre pour modifier une capture : l'éditeur d'annotations (une image), ou l'éditeur de GIF
/// et de vidéo.
pub enum Bench {
    Annotate(Box<Editor>),
    Media(Box<crate::mediaedit::MediaEdit>),
}

impl Bench {
    pub fn open(ctx: &egui::Context, path: &Path) -> Option<Bench> {
        if crate::common::is_gif(path) || crate::common::is_video(path) {
            crate::mediaedit::MediaEdit::open(path).map(|t| Bench::Media(Box::new(t)))
        } else {
            Editor::open(ctx, path).map(|e| Bench::Annotate(Box::new(e)))
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) -> Exit {
        match self {
            Bench::Annotate(e) => e.ui(ui),
            Bench::Media(t) => t.ui(ui),
        }
    }

    /// La galerie se ferme.
    pub fn stop_work(&self) {
        if let Bench::Media(t) = self {
            t.stop_work();
        }
    }
}

/// Petit éditeur d'annotations : stylo, rectangle, flèche, surligneur, flou, texte, étapes numérotées.
pub struct Editor {
    path: PathBuf,
    img: RgbaImage,
    // image d'origine rognée comme l'image affichée (ce que la gomme fait réapparaître) ; rien tant
    // qu'on n'a pas rogné : c'est alors `img` (une copie de l'image en moins en mémoire)
    orig: Option<RgbaImage>,
    base: RgbaImage, // image + toutes les annotations déjà appliquées (ce qu'on voit à l'écran)
    tex: egui::TextureHandle,
    ops: Vec<Op>,
    redo: Vec<Op>, // annotations annulées, qu'on peut rétablir
    cur: Option<Op>,
    tool: Tool,
    shape: ShapeKind,
    col: [u8; 3],
    width: f32,
    ew: f32,              // taille de la gomme
    tsize: f32,           // taille du texte / des pastilles numérotées
    pending: Option<Pos2>, // emplacement du texte en cours de saisie
    buf: String,
    caret_idx: usize, // position du curseur dans le texte en cours de saisie
    status: String,
    confirm: bool,   // confirmation avant de remplacer l'original
    close_ask: bool, // confirmation avant de fermer sans enregistrer
    /// les annotations telles qu'enregistrées la dernière fois (l'éditeur reste ouvert après)
    saved_ops: Vec<Op>,
    /// « Enregistré : … », montré tant que les annotations n'ont pas changé depuis
    saved_note: Option<String>,
    dirty: Option<[u32; 4]>, // zone à renvoyer à la carte graphique (gomme)
    zoom: crate::zoom::Zoom, // zoom et déplacement dans l'image
}

/// Applique une annotation à l'image affichée ; le rognage s'applique aussi à l'image d'origine
/// (la gomme doit faire réapparaître les bons pixels ensuite).
fn apply_both(base: &mut RgbaImage, orig: &mut Option<RgbaImage>, img: &RgbaImage, op: &Op) {
    if let Op::Crop { a, b } = op {
        let (x, y, w, h) = crop_box(base, *a, *b);
        *base = image::imageops::crop_imm(base, x, y, w, h).to_image();
        let src = orig.as_ref().unwrap_or(img);
        *orig = Some(image::imageops::crop_imm(src, x, y, w, h).to_image());
    } else {
        apply(base, orig.as_ref().unwrap_or(img), op);
    }
}


impl Editor {
    pub fn open(ctx: &egui::Context, path: &Path) -> Option<Editor> {
        if crate::common::is_gif(path) {
            return None; // un GIF animé perdrait son animation : pas d'annotations
        }
        let img = image::open(path).ok()?.to_rgba8();
        let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
        let tex = ctx.load_texture("editor", ci, Default::default());
        // taille de texte par défaut proportionnelle à l'image (lisible en 1080p comme en 4K)
        let tsize = (img.width() as f32 / 45.0).clamp(18.0, 90.0);
        Some(Editor {
            path: path.to_path_buf(),
            base: img.clone(),
            orig: None,
            img,
            tex,
            ops: Vec::new(),
            redo: Vec::new(),
            cur: None,
            tool: Tool::Pen,
            shape: ShapeKind::Rect,
            col: [239, 68, 68],
            width: 6.0,
            ew: 24.0,
            tsize,
            pending: None,
            buf: String::new(),
            caret_idx: 0,
            status: String::new(),
            confirm: false,
            close_ask: false,
            saved_ops: Vec::new(),
            saved_note: None,
            dirty: None,
            zoom: Default::default(),
        })
    }

    /// Image finale = image d'origine + toutes les annotations (identique à ce qu'on voit).
    fn render(&self) -> RgbaImage {
        self.base.clone()
    }

    fn upload_full(&mut self) {
        let (w, h) = (self.base.width() as usize, self.base.height() as usize);
        let ci = egui::ColorImage::from_rgba_unmultiplied([w, h], self.base.as_raw());
        self.tex.set(ci, Default::default());
    }

    /// Renvoie seulement un rectangle [x0,x1) × [y0,y1) à la carte graphique (rapide, pour la gomme).
    fn upload_region(&mut self, x0: u32, y0: u32, x1: u32, y1: u32) {
        let (w, h) = (x1.saturating_sub(x0) as usize, y1.saturating_sub(y0) as usize);
        if w == 0 || h == 0 {
            return;
        }
        let mut buf = Vec::with_capacity(w * h * 4);
        for y in y0..y1 {
            for x in x0..x1 {
                buf.extend_from_slice(&self.base.get_pixel(x, y).0);
            }
        }
        let ci = egui::ColorImage::from_rgba_unmultiplied([w, h], &buf);
        self.tex.set_partial([x0 as usize, y0 as usize], ci, Default::default());
    }

    fn mark_dirty(&mut self, a: Pos2, b: Pos2, r: f32) {
        let (w, h) = (self.base.width() as f32, self.base.height() as f32);
        let x0 = (a.x.min(b.x) - r - 1.0).floor().clamp(0.0, w) as u32;
        let y0 = (a.y.min(b.y) - r - 1.0).floor().clamp(0.0, h) as u32;
        let x1 = (a.x.max(b.x) + r + 1.0).ceil().clamp(0.0, w) as u32;
        let y1 = (a.y.max(b.y) + r + 1.0).ceil().clamp(0.0, h) as u32;
        self.dirty = Some(match self.dirty {
            Some([a0, b0, a1, b1]) => [a0.min(x0), b0.min(y0), a1.max(x1), b1.max(y1)],
            None => [x0, y0, x1, y1],
        });
    }

    /// Ajoute une annotation. `applied` = déjà dessinée sur l'image (cas de la gomme, appliquée en direct).
    fn commit(&mut self, op: Op, applied: bool) {
        if !applied {
            let resized = matches!(op, Op::Crop { .. });
            apply_both(&mut self.base, &mut self.orig, &self.img, &op);
            self.upload_full();
            if resized {
                self.zoom = Default::default(); // nouvelle taille : on revient à « ajusté »
            }
        }
        self.ops.push(op);
        self.redo.clear(); // une nouvelle annotation remplace ce qu'on aurait pu rétablir
    }

    /// Recalcule l'image depuis l'original en rejouant toutes les annotations.
    fn rebuild(&mut self) {
        let before = self.base.dimensions();
        let (mut base, mut orig) = (self.img.clone(), None);
        for op in &self.ops {
            apply_both(&mut base, &mut orig, &self.img, op);
        }
        (self.base, self.orig) = (base, orig);
        self.upload_full();
        if self.base.dimensions() != before {
            self.zoom = Default::default();
        }
    }

    fn undo(&mut self) {
        if let Some(op) = self.ops.pop() {
            self.redo.push(op);
            self.rebuild();
        }
    }

    /// Remet la dernière annotation annulée.
    fn redo(&mut self) {
        if let Some(op) = self.redo.pop() {
            let resized = matches!(op, Op::Crop { .. });
            apply_both(&mut self.base, &mut self.orig, &self.img, &op);
            self.upload_full();
            if resized {
                self.zoom = Default::default();
            }
            self.ops.push(op);
        }
    }

    fn copy_path(&self) -> PathBuf {
        let stem = self.path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let ext = self.path.extension().and_then(|e| e.to_str()).unwrap_or("png");
        let mut p = self.path.with_file_name(format!("{stem}_edit.{ext}"));
        let mut n = 2;
        while p.exists() {
            p = self.path.with_file_name(format!("{stem}_edit{n}.{ext}"));
            n += 1;
        }
        p
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) -> Exit {
        let mut exit = Exit::None;
        let mut save: Option<bool> = None; // Some(false) = copie, Some(true) = remplacer l'original
        let mut undo = false;
        let mut redo = false;
        // la barre d'outils garde sa place : si la fenêtre est trop étroite, elle est coupée au lieu d'élargir la toile
        let (can_undo, can_redo) = (!self.ops.is_empty(), !self.redo.is_empty());
        let (mut copy, mut confirm) = (false, false);
        let acc = crate::gallery::ui_kit::accent_of(ui.visuals());
        // ligne 1 : Fermer et les outils à gauche ; historique, copie et enregistrement calés à droite
        crate::gallery::ui_kit::contained(ui, |ui| {
            use crate::gallery::form::{ghost, pill, split_row};
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            let ic = |i: &str, t: &str| format!("{i}  {t}");
            split_row(
                ui,
                "editor_bar",
                |ui| {
                    if ghost(ui, icons::BACK, tr("← Fermer").trim_start_matches("← ")).clicked() {
                        // des annotations pas encore enregistrées : on demande d'abord
                        if self.ops == self.saved_ops && self.cur.is_none() && (self.pending.is_none() || self.buf.trim().is_empty()) {
                            exit = Exit::Close;
                        } else {
                            self.close_ask = true;
                        }
                    }
                    // les outils, regroupés dans une pilule en retrait ; l'outil choisi est plein de la couleur d'accent
                    let inset = ui.visuals().extreme_bg_color;
                    egui::Frame::none().fill(inset).rounding(21.0).inner_margin(egui::Margin::same(4.0)).show(ui, |ui| {
                        crate::gallery::form::row_of(ui, crate::annot::TOOL_H, true, |ui| {
                            ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
                            if tool_btn(ui, self.tool == Tool::Pen, icons::PEN, tr("Stylo"), false).clicked() {
                                self.tool = Tool::Pen;
                            }
                            let cur_shape = SHAPES.iter().find(|s| s.0 == self.shape).map(|s| tr(s.1)).unwrap_or(tr("Rectangle"));
                            let on = self.tool == Tool::Shape;
                            let sr = tool_btn_shape(ui, on, icons::SHAPES, tr("Formes"), true, on.then_some(self.shape));
                            let sr = if on { sr.on_hover_text(trf("Formes : {0}", &[&cur_shape])) } else { sr };
                            let pop = ui.make_persistent_id("shapes_popup");
                            if sr.clicked() {
                                ui.memory_mut(|m| m.toggle_popup(pop));
                            }
                            egui::popup::popup_below_widget(ui, pop, &sr, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                // largeur : le plus long des noms + la vignette de la forme + la coche
                                let w = SHAPES
                                    .iter()
                                    .map(|s| ui.painter().layout_no_wrap(tr(s.1).to_string(), FontId::proportional(14.5), Color32::PLACEHOLDER).size().x)
                                    .fold(0.0_f32, f32::max)
                                    + 92.0;
                                let w = w.max(200.0);
                                ui.set_min_width(w);
                                for (k, name) in SHAPES {
                                    if shape_row(ui, w, self.tool == Tool::Shape && self.shape == k, k, tr(name)).clicked() {
                                        self.shape = k;
                                        self.tool = Tool::Shape;
                                    }
                                }
                            });
                            for (t, i, n) in [
                                (Tool::Highlight, icons::HIGHLIGHT, tr("Surligneur")),
                                (Tool::Blur, icons::BLUR, tr("Flou")),
                                (Tool::Text, icons::TEXT, tr("Texte")),
                                (Tool::Step, icons::STEP, tr("Étape n°")),
                                (Tool::Eraser, icons::ERASER, tr("Gomme")),
                                (Tool::Crop, icons::CROP, tr("Rogner")),
                            ] {
                                if tool_btn(ui, self.tool == t, i, n, false).clicked() {
                                    self.tool = t;
                                }
                            }
                        });
                    });
                },
                |ui| {
                    if ui.add_enabled_ui(can_undo, |ui| pill(ui, icons::UNDO, tr("Annuler|modif"))).inner.on_hover_text(tr("Annuler (Ctrl+Z)")).clicked() {
                        undo = true;
                    }
                    if ui.add_enabled_ui(can_redo, |ui| pill(ui, icons::REDO, tr("Rétablir"))).inner.on_hover_text(tr("Rétablir (Ctrl+Y)")).clicked() {
                        redo = true;
                    }
                    if pill(ui, icons::COPY, tr("Copier")).on_hover_text(tr("Copier l'image annotée dans le presse-papiers")).clicked() {
                        copy = true;
                    }
                    let save_btn = egui::Button::new(egui::RichText::new(ic(icons::SAVE, tr("Enregistrer"))).color(on_accent(acc)).family(egui::FontFamily::Name("bold".into())))
                        .fill(acc)
                        .stroke(Stroke::NONE)
                        .rounding(18.0)
                        .min_size(vec2(0.0, 36.0));
                    if ui.add(save_btn).on_hover_text(tr("Enregistre une copie annotée (l'original est conservé)")).clicked() {
                        save = Some(false);
                    }
                    crate::gallery::ui_kit::dropdown(ui, &ic(icons::MORE, tr("Plus…")), false, |ui| {
                        if crate::gallery::ui_kit::menu_item(ui, icons::REPLACE, tr("Remplacer l'original"), false, "").clicked() {
                            confirm = true;
                            crate::gallery::ui_kit::close_dropdown(ui);
                        }
                    });
                },
            );
        });
        if copy {
            copy_to_clipboard(&self.render());
            self.status = format!("{}  {}", icons::COPY, tr("Copiée dans le presse-papiers"));
            self.saved_note = None;
        }
        if confirm {
            self.confirm = true;
        }
        if self.pending.is_none() {
            // Ctrl+Z : annuler · Ctrl+Y ou Ctrl+Maj+Z : rétablir
            let (z, y, shift) = ui.input(|i| (i.modifiers.command && i.key_pressed(Key::Z), i.modifiers.command && i.key_pressed(Key::Y), i.modifiers.shift));
            if z && !shift {
                undo = true;
            }
            if y || (z && shift) {
                redo = true;
            }
        }
        if undo {
            self.undo();
        } else if redo {
            self.redo();
        }

        // ligne 2 : couleur et taille de l'outil, puis l'aide (ou la saisie du texte à l'emplacement cliqué)
        let (mut commit, mut cancel) = (false, false);
        crate::gallery::ui_kit::contained(ui, |ui| {
            // à la hauteur de ses boutons (« Ajouter », pendant la saisie d'un texte) même quand ils n'y sont
            // pas : l'image ne change pas de taille d'un outil à l'autre
            crate::gallery::form::row_of(ui, 36.0, true, |ui| {
                ui.set_min_height(36.0);
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                if !matches!(self.tool, Tool::Eraser | Tool::Blur | Tool::Crop) {
                    color_button(ui, "annot", &mut self.col);
                }
                let weak = ui.visuals().weak_text_color();
                let size = match self.tool {
                    Tool::Text | Tool::Step => Some((tr("Taille"), &mut self.tsize, 12.0..=160.0)),
                    Tool::Eraser => Some((tr("Taille"), &mut self.ew, 4.0..=120.0)),
                    Tool::Highlight | Tool::Blur | Tool::Crop => None,
                    _ => Some((tr("épaisseur"), &mut self.width, 2.0..=30.0)),
                };
                if let Some((name, v, range)) = size {
                    let mut c = name.chars();
                    let name = c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
                    ui.label(egui::RichText::new(name).color(weak));
                    ui.spacing_mut().slider_width = 130.0;
                    let font = egui::TextStyle::Body.resolve(ui.style());
                    let room = crate::gallery::form::number_room(ui, &format!("{:.0}", range.end()), &font);
                    ui.add(egui::Slider::new(v, range).show_value(false));
                    let (r, _) = ui.allocate_exact_size(vec2(room, ui.spacing().interact_size.y), Sense::hover());
                    ui.painter().text(r.left_center(), Align2::LEFT_CENTER, format!("{:.0}", *v), font, weak);
                }
                ui.add_space(12.0);
                if self.pending.is_some() {
                    ui.label(tr("Texte :"));
                    let out = egui::TextEdit::singleline(&mut self.buf).desired_width(340.0).margin(vec2(12.0, 9.0)).show(ui);
                    let r = out.response;
                    if let Some(cr) = out.cursor_range {
                        self.caret_idx = cr.primary.ccursor.index; // suit les flèches, Début/Fin, la souris…
                    }
                    r.request_focus();
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        commit = true;
                    }
                    if crate::gallery::form::accent_pill(ui, icons::CHECK, tr("Ajouter")).clicked() {
                        commit = true;
                    }
                    if crate::gallery::form::ghost(ui, "", tr("Annuler")).clicked() {
                        cancel = true;
                    }
                } else {
                    let saved = self.saved_note.as_deref().filter(|_| self.ops == self.saved_ops);
                    let hint = if self.tool == Tool::Crop {
                        tr("Rogner : glisse sur l'image pour garder seulement ce rectangle · Ctrl+Z pour revenir en arrière")
                    } else if let Some(n) = saved {
                        n
                    } else if self.status.is_empty() {
                        tr("Glisse sur l'image pour annoter · Texte et Étape n° : clique à l'endroit voulu · Gomme : repasse sur une annotation pour l'effacer")
                    } else {
                        self.status.as_str()
                    };
                    // sur une seule ligne (en entier au survol s'il manque de la place) : avec certains outils,
                    // elle passait à la ligne et poussait l'image
                    let mut job = egui::text::LayoutJob::simple_singleline(hint.to_owned(), FontId::proportional(13.0), weak);
                    job.wrap = egui::text::TextWrapping { max_width: ui.available_size_before_wrap().x.max(60.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
                    let g = ui.painter().layout_job(job);
                    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x, 36.0), Sense::hover());
                    if g.elided {
                        resp.on_hover_text(hint);
                    }
                    ui.painter().galley(pos2(r.left(), r.center().y - g.size().y / 2.0), g, weak);
                }
            });
        });
        if commit {
            if let Some(q) = self.pending.take() {
                if !self.buf.trim().is_empty() {
                    let op = Op::Text { pos: q, text: self.buf.clone(), col: self.col, size: self.tsize };
                    self.commit(op, false);
                }
            }
            self.buf.clear();
            self.caret_idx = 0;
        }
        if cancel {
            self.pending = None;
            self.buf.clear();
            self.caret_idx = 0;
        }

        if self.close_ask {
            let lines = [tr("Les modifications non enregistrées seront perdues."), tr("Pour les garder, clique d'abord sur « Enregistrer ».")];
            match crate::gallery::ui_kit::confirm_dialog(ui.ctx(), "close_unsaved", icons::ALERT, tr("Fermer sans enregistrer ?"), &lines, tr("Fermer sans enregistrer"), false) {
                Some(true) => {
                    self.close_ask = false;
                    exit = Exit::Close;
                }
                Some(false) => self.close_ask = false,
                None => {}
            }
        }
        if self.confirm {
            // définitif : pas de validation à la touche Entrée, il faut cliquer sur le bouton rouge
            let lines = [tr("L'image d'origine sera écrasée par la version annotée."), tr("C'est définitif. Pour garder l'original, utilise plutôt « Enregistrer ».")];
            match crate::gallery::ui_kit::confirm_dialog(ui.ctx(), "replace", icons::REPLACE, tr("Remplacer l'original ?"), &lines, tr("Remplacer"), false) {
                Some(true) => {
                    self.confirm = false;
                    save = Some(true);
                }
                Some(false) => self.confirm = false,
                None => {}
            }
        }

        // zone de dessin : toute la place restante ; l'image s'y affiche avec le zoom
        // (molette : zoom · clic molette ou Espace + glisser : déplacer · + − 0 1 au clavier)
        let isz = vec2(self.base.width() as f32, self.base.height() as f32);
        let (area, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let pan = crate::zoom::Pan::Middle { space: self.cur.is_none() && self.pending.is_none() };
        let keys = self.pending.is_none() && !ui.ctx().wants_keyboard_input();
        let rect = self.zoom.update(ui, &resp, area, isz, pan, keys, false);
        let scale = rect.width() / isz.x;
        let to_img = |s: Pos2| ((s - rect.min) / scale).to_pos2();
        let panning = self.zoom.panning(ui, &resp, pan);
        let space = ui.input(|i| i.key_down(Key::Space)) && self.pending.is_none() && self.cur.is_none();
        // la barre de zoom flotte au-dessus de l'image : sous elle, on ne dessine pas et la souris reste normale
        let over_bar = self.zoom.over_controls(ui, area);
        let on_img = |p: Pos2| rect.contains(p) && !over_bar;

        // ----- clics simples -----
        if resp.clicked() && !space {
            if let Some(pos) = resp.interact_pointer_pos().filter(|&p| on_img(p)) {
                let q = to_img(pos);
                match self.tool {
                    Tool::Text => {
                        self.pending = Some(q);
                        self.buf.clear();
                        self.caret_idx = 0;
                    }
                    Tool::Step => {
                        let n = self.ops.iter().filter(|o| matches!(o, Op::Step { .. })).count() as u32 + 1;
                        let op = Op::Step { pos: q, n, col: self.col, size: self.tsize };
                        self.commit(op, false);
                    }
                    Tool::Pen => {
                        let op = Op::Pen { pts: vec![q], col: self.col, w: self.width };
                        self.commit(op, false);
                    }
                    Tool::Eraser => {
                        let ew = self.ew;
                        erase_disc(&mut self.base, self.orig.as_ref().unwrap_or(&self.img), q.x, q.y, ew / 2.0);
                        self.mark_dirty(q, q, ew / 2.0);
                        self.commit(Op::Erase { pts: vec![q], w: ew }, true);
                    }
                    _ => {}
                }
            }
        }
        // ----- glisser (bouton gauche ; la molette enfoncée et Espace servent à déplacer l'image) -----
        if resp.drag_started_by(egui::PointerButton::Primary) && !space && !panning {
            if let Some(pos) = resp.interact_pointer_pos().filter(|&p| on_img(p)) {
                let q = to_img(pos);
                let (col, w) = (self.col, self.width);
                match self.tool {
                    Tool::Pen => self.cur = Some(Op::Pen { pts: vec![q], col, w }),
                    Tool::Shape => self.cur = Some(Op::Shape { kind: self.shape, a: q, b: q, col, w }),
                    Tool::Highlight => self.cur = Some(Op::Highlight { a: q, b: q, col }),
                    Tool::Blur => self.cur = Some(Op::Blur { a: q, b: q }),
                    Tool::Crop => self.cur = Some(Op::Crop { a: q, b: q }),
                    Tool::Eraser => {
                        let ew = self.ew;
                        erase_disc(&mut self.base, self.orig.as_ref().unwrap_or(&self.img), q.x, q.y, ew / 2.0);
                        self.mark_dirty(q, q, ew / 2.0);
                        self.cur = Some(Op::Erase { pts: vec![q], w: ew });
                    }
                    Tool::Text | Tool::Step => {}
                }
            }
        }
        if resp.dragged_by(egui::PointerButton::Primary) && self.cur.is_some() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let q = to_img(pos);
                let mut stamp: Option<(Pos2, f32)> = None;
                match &mut self.cur {
                    Some(Op::Pen { pts, .. }) => pts.push(q),
                    Some(Op::Shape { b, .. })
                    | Some(Op::Highlight { b, .. })
                    | Some(Op::Blur { b, .. }) => *b = q,
                    // le rognage reste dans l'image
                    Some(Op::Crop { b, .. }) => *b = q.clamp(pos2(0.0, 0.0), pos2(self.base.width() as f32, self.base.height() as f32)),
                    Some(Op::Erase { pts, w }) => {
                        let last = pts.last().copied().unwrap_or(q);
                        stamp = Some((last, *w));
                        pts.push(q);
                    }
                    _ => {}
                }
                if let Some((last, w)) = stamp {
                    erase_line(&mut self.base, self.orig.as_ref().unwrap_or(&self.img), last, q, w); // la gomme agit en direct
                    self.mark_dirty(last, q, w / 2.0);
                }
            }
        }
        if resp.drag_stopped_by(egui::PointerButton::Primary) {
            if let Some(op) = self.cur.take() {
                let applied = matches!(op, Op::Erase { .. });
                // un rognage minuscule (simple clic) est ignoré
                let tiny = matches!(&op, Op::Crop { a, b } if (a.x - b.x).abs() < 4.0 || (a.y - b.y).abs() < 4.0);
                if !tiny {
                    self.commit(op, applied);
                }
            }
        }
        if let Some([x0, y0, x1, y1]) = self.dirty.take() {
            self.upload_region(x0, y0, x1, y1);
        }

        // ----- affichage -----
        let p = ui.painter_at(area.intersect(rect));
        p.image(self.tex.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        if let Some(op) = &self.cur {
            if let Op::Crop { a, b } = op {
                // aperçu du rognage : ce qui sera coupé est assombri, avec la taille gardée
                let s = Rect::from_min_max(rect.min + a.min(*b).to_vec2() * scale, rect.min + a.max(*b).to_vec2() * scale);
                let dim = Color32::from_black_alpha(150);
                p.rect_filled(Rect::from_min_max(rect.min, pos2(rect.max.x, s.min.y)), 0.0, dim);
                p.rect_filled(Rect::from_min_max(pos2(rect.min.x, s.max.y), rect.max), 0.0, dim);
                p.rect_filled(Rect::from_min_max(pos2(rect.min.x, s.min.y), pos2(s.min.x, s.max.y)), 0.0, dim);
                p.rect_filled(Rect::from_min_max(pos2(s.max.x, s.min.y), pos2(rect.max.x, s.max.y)), 0.0, dim);
                p.rect_stroke(s, 0.0, Stroke::new(1.5_f32, Color32::WHITE));
                let (w, h) = ((a.x - b.x).abs().round(), (a.y - b.y).abs().round());
                p.text(s.min + vec2(6.0, 6.0), Align2::LEFT_TOP, format!("{w} × {h}"), FontId::proportional(14.0), Color32::WHITE);
            } else if !matches!(op, Op::Erase { .. }) {
                paint_op(&p, op, rect.min, scale); // aperçu du tracé en cours
            }
        }
        let blink = (ui.input(|i| i.time) * 1.8) as i64 % 2 == 0;
        if let Some(q) = self.pending {
            let sp = rect.min + q.to_vec2() * scale;
            p.circle_filled(sp, 3.0, Color32::WHITE);
            paint_op(&p, &Op::Text { pos: q, text: self.buf.clone(), col: self.col, size: self.tsize }, rect.min, scale);
            // barre clignotante juste après le texte saisi
            // la barre se place après les lettres situées avant le curseur du champ de saisie
            let prefix: String = self.buf.chars().take(self.caret_idx).collect();
            let g = ui.fonts(|f| f.layout_no_wrap(prefix, bf(self.tsize * scale), rgb(self.col)));
            ui.ctx().request_repaint_after(Duration::from_millis(280));
            if blink {
                caret(&p, sp.x + g.size().x + 1.0, sp.y, line_h(self.tsize) * scale);
            }
        }

        // curseur : rond à la taille du pinceau (stylo, gomme, pastille…) ou barre clignotante pour le texte
        let brush = match self.tool {
            Tool::Pen | Tool::Shape => Some(self.width / 2.0),
            Tool::Eraser => Some(self.ew / 2.0),
            Tool::Step => Some(self.tsize * 0.7),
            _ => None,
        };
        if space && resp.hovered() && !panning {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab); // Espace enfoncé : prêt à déplacer
        } else if resp.hovered() && !panning && resp.hover_pos().map(on_img).unwrap_or(false) {
            ui.ctx().set_cursor_icon(match self.tool {
                Tool::Pen | Tool::Eraser | Tool::Step | Tool::Text => egui::CursorIcon::None,
                _ => egui::CursorIcon::Crosshair,
            });
            if let Some(pos) = resp.hover_pos() {
                if let Some(r) = brush {
                    let rr = (r * scale).max(2.0);
                    if self.tool != Tool::Eraser {
                        let c = self.col;
                        p.circle_filled(pos, rr, Color32::from_rgba_unmultiplied(c[0], c[1], c[2], 90));
                    }
                    p.circle_stroke(pos, rr + 1.0, Stroke::new(1.2_f32, Color32::from_black_alpha(170)));
                    p.circle_stroke(pos, rr, Stroke::new(1.5_f32, Color32::WHITE));
                    p.circle_filled(pos, 1.5, Color32::WHITE);
                }
                if self.tool == Tool::Text && self.pending.is_none() {
                    ui.ctx().request_repaint_after(Duration::from_millis(280));
                    if blink {
                        caret(&p, pos.x, pos.y, line_h(self.tsize) * scale);
                    }
                }
            }
        }

        self.zoom.controls(ui, area, tr("Molette : zoom · clic molette ou Espace + glisser : déplacer"));

        if let Some(replace) = save {
            let img = self.render();
            let dest = if replace { self.path.clone() } else { self.copy_path() };
            let ext = dest.extension().and_then(|e| e.to_str()).unwrap_or("png").to_lowercase();
            let ok = if ext == "jpg" || ext == "jpeg" {
                save_jpeg(&img, &dest, 92).is_some()
            } else {
                save_png(&img, &dest, 0).is_some()
            };
            if ok {
                make_thumb(&img, &thumb_path(&dest));
                // l'éditeur reste ouvert, avec les annotations (l'image d'origine est en mémoire : on
                // continue dessus, même après l'avoir remplacée)
                self.saved_ops = self.ops.clone();
                let what = if replace {
                    tr("Original remplacé").to_string()
                } else {
                    trf("Enregistré : {0}", &[&dest.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()])
                };
                self.saved_note = Some(format!("{}  {what}", icons::SUCCESS));
                self.status.clear();
                exit = Exit::Saved(dest);
            } else {
                self.saved_note = None;
                self.status = format!("{}  {}", icons::ALERT, tr("Échec de l'enregistrement"));
            }
        }
        exit
    }
}

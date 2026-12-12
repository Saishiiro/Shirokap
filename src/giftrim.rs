//! Couper un GIF : garder seulement un passage (enlever le début et la fin, par exemple le clic sur
//! « Arrêter »). S'ouvre dans la galerie à la place de l'éditeur d'annotations quand l'image est un GIF.
//!
//! Le GIF est lu une fois en entier (images brutes, petites pour un GIF enregistré par Shirokap), avec
//! quelques images complètes mises de côté à intervalle régulier : afficher n'importe quel moment ne
//! demande alors de recomposer que quelques images. À l'enregistrement, le passage gardé est réécrit
//! (seules les parties qui changent, comme à l'enregistrement d'un GIF).
use crate::common::*;
use crate::editor::Exit;
use crate::gallery::form::{accent_pill, ghost, pill, split_row};
use crate::gallery::ui_kit::{accent_of, close_dropdown, confirm_dialog, contained, dropdown, menu_item};
use crate::i18n::*;
use crate::icons;
use eframe::egui::{self, pos2, vec2, Align2, Color32, CursorIcon, FontId, Key, Rect, Sense, Stroke};
use gif::DisposalMethod;
use std::{
    path::{Path, PathBuf},
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};

/// Une image du GIF telle qu'elle est stockée : un rectangle de pixels (indices dans une palette).
struct Raw {
    left: usize,
    top: usize,
    w: usize,
    h: usize,
    idx: Vec<u8>,
    pal: Option<Vec<u8>>,
    transp: Option<u8>,
    dispose: DisposalMethod,
}

/// L'écran du GIF après une image : ce qu'on voit, et ce qu'il faudra effacer avant la suivante.
#[derive(Clone)]
struct State {
    canvas: Vec<u8>, // RGBA
    pending: Option<((usize, usize, usize, usize), DisposalMethod)>,
    saved: Option<Vec<u8>>, // pour « revenir à l'image d'avant »
}

struct Anim {
    w: usize,
    h: usize,
    global: Option<Vec<u8>>,
    frames: Vec<Raw>,
    start: Vec<u32>, // début de chaque image (ms)
    delay: Vec<u32>, // durée de chaque image (ms)
    total: u32,
    marks: Vec<(usize, State)>, // images complètes mises de côté
}

impl Anim {
    /// Lit tout le GIF. Refuse un GIF trop lourd pour être coupé ici.
    fn load(path: &Path) -> Result<Anim, String> {
        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let mut opts = gif::DecodeOptions::new();
        opts.set_color_output(gif::ColorOutput::Indexed);
        let mut dec = opts.read_info(std::io::BufReader::new(file)).map_err(|e| e.to_string())?;
        let (w, h) = (dec.width() as usize, dec.height() as usize);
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
                idx: f.buffer.to_vec(),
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
    fn step(&self, st: &mut State, k: usize) {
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
                let Some(&i) = f.idx.get(row * f.w + col) else { break };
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
    fn state_at(&self, k: usize) -> State {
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

    /// L'image affichée au temps `t` (ms).
    fn frame_at(&self, t: f32) -> usize {
        let t = t.max(0.0) as u32;
        self.start.partition_point(|&s| s <= t).saturating_sub(1).min(self.frames.len() - 1)
    }

    /// Écrit les images `a` à `b` dans `out`. Renvoie la première (pour la miniature).
    fn write(&self, a: usize, b: usize, out: &Path) -> Result<image::RgbaImage, String> {
        let mut gw = crate::gif::GifWriter::new(out, self.w as u32, self.h as u32)?;
        let mut st = self.state_at(a);
        let first = st.canvas.clone();
        gw.push(0.0, st.canvas.clone())?;
        for k in a + 1..=b {
            self.step(&mut st, k);
            gw.push((self.start[k] - self.start[a]) as f64 / 1000.0, st.canvas.clone())?;
        }
        gw.finish((self.start[b] + self.delay[b] - self.start[a]) as f64 / 1000.0)?;
        image::RgbaImage::from_raw(self.w as u32, self.h as u32, first).ok_or_else(|| "bad frame".to_string())
    }
}

/// Boutons de lecture sous le GIF.
#[derive(Clone, Copy, PartialEq)]
enum Go {
    Start,
    Prev,
    Play,
    Next,
    End,
}

#[derive(Clone, Copy, PartialEq)]
enum Drag {
    Start,
    End,
    Head,
}

pub struct GifTrim {
    path: PathBuf,
    loading: Option<mpsc::Receiver<Result<Anim, String>>>,
    anim: Option<Arc<Anim>>,
    error: Option<String>,
    tex: Option<egui::TextureHandle>,
    shown: Option<(usize, State)>, // image affichée
    cur: usize,                    // image en cours (tête de lecture)
    a: usize,                      // première image gardée
    b: usize,                      // dernière image gardée
    playing: bool,
    next_at: Instant,
    drag: Option<Drag>,
    confirm: bool,
    saving: Option<(bool, mpsc::Receiver<Result<PathBuf, String>>)>,
}

impl GifTrim {
    pub fn open(path: &Path) -> Option<GifTrim> {
        if !is_gif(path) || !path.exists() {
            return None;
        }
        let (tx, rx) = mpsc::channel();
        let p = path.to_path_buf();
        std::thread::spawn(move || {
            let _ = tx.send(Anim::load(&p));
        });
        Some(GifTrim {
            path: path.to_path_buf(),
            loading: Some(rx),
            anim: None,
            error: None,
            tex: None,
            shown: None,
            cur: 0,
            a: 0,
            b: 0,
            playing: false,
            next_at: Instant::now(),
            drag: None,
            confirm: false,
            saving: None,
        })
    }

    /// Met la texture à jour si l'image en cours a changé.
    fn show(&mut self, ctx: &egui::Context) {
        let Some(an) = self.anim.clone() else { return };
        if self.shown.as_ref().is_some_and(|s| s.0 == self.cur) && self.tex.is_some() {
            return;
        }
        let st = match self.shown.take() {
            Some((k, mut st)) if k + 1 == self.cur => {
                an.step(&mut st, self.cur); // image suivante (lecture) : rien à recomposer
                st
            }
            _ => an.state_at(self.cur),
        };
        let img = egui::ColorImage::from_rgba_unmultiplied([an.w, an.h], &st.canvas);
        match &mut self.tex {
            Some(t) => t.set(img, egui::TextureOptions::LINEAR),
            None => self.tex = Some(ctx.load_texture("gif_trim", img, egui::TextureOptions::LINEAR)),
        }
        self.shown = Some((self.cur, st));
    }

    /// Chemin de la copie : « nom_edit.gif » (puis _edit2…), comme l'éditeur d'annotations.
    fn copy_path(&self) -> PathBuf {
        let stem = self.path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let mut p = self.path.with_file_name(format!("{stem}_edit.gif"));
        let mut n = 2;
        while p.exists() {
            p = self.path.with_file_name(format!("{stem}_edit{n}.gif"));
            n += 1;
        }
        p
    }

    fn save(&mut self, replace: bool) {
        let Some(an) = self.anim.clone() else { return };
        let (a, b) = (self.a, self.b);
        let target = if replace { self.path.clone() } else { self.copy_path() };
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            // écrit à côté, puis remplace : l'original reste intact si quelque chose échoue
            let tmp = target.with_extension("gif.part");
            let r = an.write(a, b, &tmp).and_then(|first| {
                std::fs::rename(&tmp, &target).map_err(|e| e.to_string())?;
                make_thumb(&first, &thumb_path(&target));
                Ok(target.clone())
            });
            if r.is_err() {
                let _ = std::fs::remove_file(&tmp);
            }
            let _ = tx.send(r);
        });
        self.playing = false;
        self.saving = Some((replace, rx));
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) -> Exit {
        let ctx = ui.ctx().clone();
        let mut exit = Exit::None;
        // chargement terminé ?
        if let Some(rx) = &self.loading {
            match rx.try_recv() {
                Ok(Ok(an)) => {
                    self.b = an.frames.len() - 1;
                    self.anim = Some(Arc::new(an));
                    self.loading = None;
                }
                Ok(Err(e)) => {
                    log(&format!("GIF trim: cannot read {}: {e}", self.path.display()));
                    self.error = Some(if e == "too big" { tr("Ce GIF est trop lourd pour être coupé ici.").to_string() } else { tr("Impossible de lire ce GIF.").to_string() });
                    self.loading = None;
                }
                Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(50)),
                Err(mpsc::TryRecvError::Disconnected) => self.loading = None,
            }
        }
        // enregistrement terminé ?
        if let Some((_, rx)) = &self.saving {
            match rx.try_recv() {
                Ok(Ok(p)) => return Exit::Saved(p),
                Ok(Err(e)) => {
                    log(&format!("GIF trim: save failed: {e}"));
                    self.error = Some(tr("Échec de l'enregistrement du GIF (voir le journal)").to_string());
                    self.saving = None;
                }
                Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(50)),
                Err(mpsc::TryRecvError::Disconnected) => self.saving = None,
            }
        }
        let busy = self.saving.is_some();
        let ready = self.anim.is_some() && !busy;
        let acc = accent_of(ui.visuals());

        // barre du haut : Fermer · titre … Enregistrer (une copie) · Plus… > Remplacer l'original
        let mut save: Option<bool> = None;
        let mut confirm = false;
        contained(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            split_row(
                ui,
                "giftrim_bar",
                |ui| {
                    if ghost(ui, icons::BACK, tr("← Fermer").trim_start_matches("← ")).clicked() {
                        exit = Exit::Close;
                    }
                    // couleur du texte du thème (le « texte fort » d'egui est celui posé sur la couleur d'accent)
                    let title = crate::gallery::ui_kit::bold_text(&format!("{}  {}", icons::CUT, tr("Couper le GIF")), 16.0);
                    ui.label(title.color(ui.visuals().text_color()));
                },
                |ui| {
                    ui.add_enabled_ui(ready, |ui| {
                        if accent_pill(ui, icons::SAVE, tr("Enregistrer")).on_hover_text(tr("Enregistre une copie coupée (l'original est conservé)")).clicked() {
                            save = Some(false);
                        }
                        dropdown(ui, &format!("{}  {}", icons::MORE, tr("Plus…")), false, |ui| {
                            if menu_item(ui, icons::REPLACE, tr("Remplacer l'original"), false, "").clicked() {
                                confirm = true;
                                close_dropdown(ui);
                            }
                        });
                    });
                },
            );
        });
        if confirm {
            self.confirm = true;
        }
        if self.confirm {
            let lines = [tr("Le GIF d'origine sera remplacé par la version coupée."), tr("C'est définitif. Pour garder l'original, utilise plutôt « Enregistrer ».")];
            match confirm_dialog(&ctx, "giftrim_replace", icons::REPLACE, tr("Remplacer l'original ?"), &lines, tr("Remplacer"), false) {
                Some(true) => {
                    self.confirm = false;
                    save = Some(true);
                }
                Some(false) => self.confirm = false,
                None => {}
            }
        }
        if let Some(r) = save {
            self.save(r);
        }

        let Some(an) = self.anim.clone() else {
            // chargement, ou GIF illisible
            let (area, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
            let msg = self.error.clone().unwrap_or_else(|| tr("Chargement du GIF…").to_string());
            ui.painter().text(area.center(), Align2::CENTER_CENTER, msg, FontId::proportional(15.0), ui.visuals().weak_text_color());
            return exit;
        };
        let n = an.frames.len();

        // lecture en boucle du passage gardé
        if self.playing && Instant::now() >= self.next_at {
            self.cur = if self.cur >= self.b || self.cur < self.a { self.a } else { self.cur + 1 };
            self.next_at = Instant::now() + Duration::from_millis(an.delay[self.cur] as u64);
        }
        if self.playing {
            ctx.request_repaint_after(self.next_at.saturating_duration_since(Instant::now()));
        }
        // clavier : Espace = lecture · ← → = image par image · Début / Fin
        if ready && !ctx.wants_keyboard_input() && !self.confirm {
            let (space, left, right, home, end) = ui.input(|i| {
                (i.key_pressed(Key::Space), i.key_pressed(Key::ArrowLeft), i.key_pressed(Key::ArrowRight), i.key_pressed(Key::Home), i.key_pressed(Key::End))
            });
            if space {
                self.toggle_play(&an);
            }
            if left || right || home || end {
                self.playing = false;
                self.cur = if home {
                    self.a
                } else if end {
                    self.b
                } else if left {
                    self.cur.saturating_sub(1)
                } else {
                    (self.cur + 1).min(n - 1)
                };
            }
        }

        // image : toute la place au-dessus de la frise
        let bottom = 132.0 + 60.0; // boutons de lecture, puis boutons et frise
        let avail = ui.available_size();
        let (area, _) = ui.allocate_exact_size(vec2(avail.x, (avail.y - bottom).max(60.0)), Sense::hover());
        self.show(&ctx);
        if let Some(t) = &self.tex {
            let isz = vec2(an.w as f32, an.h as f32);
            let s = ((area.width() - 24.0) / isz.x).min((area.height() - 24.0) / isz.y).clamp(0.01, 2.0);
            let r = Rect::from_center_size(area.center(), isz * s);
            ui.painter().rect_filled(r, 0.0, ui.visuals().extreme_bg_color);
            ui.painter().image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            // en dehors du passage gardé : image grisée
            if self.cur < self.a || self.cur > self.b {
                ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(140));
                ui.painter().text(r.center(), Align2::CENTER_CENTER, tr("Coupé"), FontId::proportional(18.0), Color32::WHITE);
            }
        }
        if busy {
            ui.painter().text(area.center() + vec2(0.0, area.height() / 2.0 - 16.0), Align2::CENTER_CENTER, tr("Enregistrement du GIF…"), FontId::proportional(14.0), ui.visuals().text_color());
            ctx.request_repaint_after(Duration::from_millis(100));
        }

        let fmt = |ms: u32| format!("{}:{:05.2}", ms / 60000, (ms % 60000) as f32 / 1000.0);
        // sous le GIF, au milieu : début du passage, image précédente, lecture, image suivante, fin du
        // passage, et le moment affiché
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 60.0), Sense::hover());
        if let Some(go) = self.transport(ui, row, &an, ready, &fmt) {
            if go != Go::Play {
                self.playing = false; // se déplacer arrête la lecture
            }
            match go {
                Go::Start => self.cur = self.a,
                Go::Prev => self.cur = self.cur.saturating_sub(1),
                Go::Play => self.toggle_play(&an),
                Go::Next => self.cur = (self.cur + 1).min(n - 1),
                Go::End => self.cur = self.b,
            }
        }

        // boutons : début ici, fin ici ; à droite le passage gardé
        contained(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            ui.add_enabled_ui(ready, |ui| {
                ui.horizontal(|ui| {
                    if pill(ui, icons::MARK_IN, tr("Début ici")).on_hover_text(tr("Le GIF commencera à l'image affichée")).clicked() {
                        self.a = self.cur.min(self.b);
                    }
                    if pill(ui, icons::MARK_OUT, tr("Fin ici")).on_hover_text(tr("Le GIF finira à l'image affichée")).clicked() {
                        self.b = self.cur.max(self.a);
                    }
                    let kept = an.start[self.b] + an.delay[self.b] - an.start[self.a];
                    let info = trf("{0} → {1}  ·  {2} gardés sur {3}  ·  {4} images", &[&fmt(an.start[self.a]), &fmt(an.start[self.b] + an.delay[self.b]), &fmt(kept), &fmt(an.total), &(self.b - self.a + 1)]);
                    ui.label(egui::RichText::new(info).color(ui.visuals().weak_text_color()));
                });
            });
        });

        // frise : passage gardé entre deux poignées, tête de lecture
        ui.add_space(6.0);
        let (track, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click_and_drag());
        let track = track.shrink2(vec2(24.0, 2.0));
        let x_of = |ms: u32| track.left() + track.width() * ms as f32 / an.total.max(1) as f32;
        let ms_of = |x: f32| (x - track.left()) / track.width() * an.total as f32;
        let (xa, xb) = (x_of(an.start[self.a]), x_of(an.start[self.b] + an.delay[self.b]));
        let near = |p: egui::Pos2, x: f32| (p.x - x).abs() <= 10.0;
        if ready {
            if let Some(p) = resp.hover_pos() {
                if near(p, xa) || near(p, xb) {
                    ctx.set_cursor_icon(CursorIcon::ResizeHorizontal);
                }
            }
            if resp.drag_started() || resp.clicked() {
                if let Some(p) = resp.interact_pointer_pos() {
                    self.drag = Some(if near(p, xa) && (p.x <= xb || !near(p, xb)) {
                        Drag::Start
                    } else if near(p, xb) {
                        Drag::End
                    } else {
                        Drag::Head
                    });
                    self.playing = false;
                }
            }
            if let (Some(d), Some(p)) = (self.drag, resp.interact_pointer_pos()) {
                match d {
                    Drag::Start => {
                        self.a = an.frame_at(ms_of(p.x) + 1.0).min(self.b);
                        self.cur = self.a;
                    }
                    Drag::End => {
                        self.b = an.frame_at(ms_of(p.x) - 1.0).max(self.a);
                        self.cur = self.b;
                    }
                    Drag::Head => self.cur = an.frame_at(ms_of(p.x)),
                }
            }
            if !resp.dragged() && !resp.clicked() && !resp.drag_started() {
                self.drag = None;
            }
        }
        let p = ui.painter();
        let v = ui.visuals();
        let (bg, text) = (v.extreme_bg_color, v.text_color());
        p.rect_filled(track, 8.0, bg);
        // repères des images (s'il n'y en a pas trop), dans la couleur du texte : visibles sur tous les thèmes
        if n <= 400 {
            for k in 1..n {
                let x = x_of(an.start[k]);
                p.line_segment([pos2(x, track.bottom() - 8.0), pos2(x, track.bottom() - 3.0)], Stroke::new(1.0_f32, text.gamma_multiply(0.35)));
            }
        }
        // passage gardé : couleur d'accent, ou couleur du texte si l'accent se voit mal sur ce fond
        // (accent blanc sur un thème clair, noir sur un thème sombre…)
        let mark = if crate::gallery::ui_kit::contrast(acc, bg) >= 3.0 { acc } else { text };
        let kept = Rect::from_min_max(pos2(xa, track.top()), pos2(xb, track.bottom()));
        p.rect_filled(kept, 6.0, acc.gamma_multiply(0.25));
        p.rect_stroke(kept, 6.0, Stroke::new(1.5_f32, mark));
        for x in [xa, xb] {
            let hdl = Rect::from_center_size(pos2(x, track.center().y), vec2(10.0, track.height() + 4.0));
            p.rect_filled(hdl, 4.0, acc);
            if mark != acc {
                p.rect_stroke(hdl, 4.0, Stroke::new(1.5_f32, mark));
            }
            for dy in [-5.0, 0.0, 5.0] {
                p.line_segment([pos2(x - 2.0, track.center().y + dy), pos2(x + 2.0, track.center().y + dy)], Stroke::new(1.0_f32, crate::picker::on_accent(acc)));
            }
        }
        // tête de lecture : trait blanc bordé de noir, lisible sur n'importe quel fond
        let xh = x_of(an.start[self.cur] + an.delay[self.cur] / 2);
        let (top, bot) = (pos2(xh, track.top() - 6.0), pos2(xh, track.bottom() + 4.0));
        p.line_segment([top, bot], Stroke::new(4.0_f32, Color32::from_black_alpha(190)));
        p.line_segment([top, bot], Stroke::new(2.0_f32, Color32::WHITE));
        p.circle_filled(top, 5.5, Color32::from_black_alpha(190));
        p.circle_filled(top, 4.0, Color32::WHITE);
        exit
    }

    /// Boutons de lecture, en pilule centrée dans `row`. Renvoie le bouton cliqué.
    fn transport(&self, ui: &mut egui::Ui, row: Rect, an: &Anim, ready: bool, fmt: &dyn Fn(u32) -> String) -> Option<Go> {
        let v = ui.visuals().clone();
        let (text, fill) = (v.text_color(), v.widgets.inactive.weak_bg_fill);
        let acc = accent_of(&v);
        let time = format!("{} / {}", fmt(an.start[self.cur]), fmt(an.total));
        let tw = ui.painter().layout_no_wrap(time.clone(), FontId::monospace(13.0), text).size().x;
        let (b, play, gap, pad) = (36.0, 44.0, 6.0, 8.0);
        let w = pad * 2.0 + b * 4.0 + play + gap * 5.0 + tw + 8.0;
        let bar = Rect::from_center_size(row.center(), vec2(w, 52.0));
        let p = ui.painter();
        p.rect_filled(bar, 26.0, fill);
        p.rect_stroke(bar, 26.0, v.widgets.noninteractive.bg_stroke);
        let play_icon = if self.playing { icons::PAUSE } else { icons::PLAY };
        let buttons = [
            (Go::Start, icons::SKIP_BACK, tr("Début du passage (Début)"), b),
            (Go::Prev, icons::PREV, tr("Image précédente (←)"), b),
            (Go::Play, play_icon, if self.playing { tr("Pause (Espace)") } else { tr("Lecture (Espace)") }, play),
            (Go::Next, icons::NEXT, tr("Image suivante (→)"), b),
            (Go::End, icons::SKIP_FWD, tr("Fin du passage (Fin)"), b),
        ];
        let mut x = bar.left() + pad;
        let mut out = None;
        for (go, icon, tip, size) in buttons {
            let r = Rect::from_center_size(pos2(x + size / 2.0, bar.center().y), vec2(size, size));
            x += size + gap;
            let resp = ui.interact(r, ui.id().with(("gif_transport", go as u8)), if ready { Sense::click() } else { Sense::hover() });
            let hov = ui.ctx().animate_bool_with_time(resp.id.with("h"), ready && resp.hovered(), 0.12);
            let p = ui.painter();
            if go == Go::Play {
                // lecture : rond plein de la couleur d'accent (bordé du texte si l'accent se voit mal ici)
                p.circle_filled(r.center(), size / 2.0, acc.lerp_to_gamma(crate::picker::on_accent(acc), 0.12 * hov));
                if crate::gallery::ui_kit::contrast(acc, fill) < 3.0 {
                    p.circle_stroke(r.center(), size / 2.0, Stroke::new(1.5_f32, text));
                }
                p.text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(18.0), crate::picker::on_accent(acc));
            } else {
                if hov > 0.0 {
                    p.circle_filled(r.center(), size / 2.0, v.widgets.hovered.weak_bg_fill.gamma_multiply(hov));
                }
                p.text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(16.0), if ready { text } else { v.weak_text_color() });
            }
            if ready && resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if resp.on_hover_text(tip).clicked() {
                out = Some(go);
            }
        }
        ui.painter().text(pos2(x + 2.0, bar.center().y), Align2::LEFT_CENTER, time, FontId::monospace(13.0), text);
        out
    }

    fn toggle_play(&mut self, an: &Anim) {
        self.playing = !self.playing;
        if self.playing {
            if self.cur < self.a || self.cur >= self.b {
                self.cur = self.a;
            }
            self.next_at = Instant::now() + Duration::from_millis(an.delay[self.cur] as u64);
        }
    }
}

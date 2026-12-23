//! Fenêtre de désinstallation, ouverte par le désinstallateur de Windows (`--uninstall`) : ce que Shirokap
//! laisse sur le PC, avec la place prise, et des cases décochées pour le supprimer aussi. Elle ne supprime
//! rien elle-même : sa réponse est un code de sortie (voir `crate::uninstall`). Version portable
//! (`--uninstall-portable`) : pas de désinstallateur, elle fait le travail et dit ce qu'il reste.
use super::*;
use crate::uninstall::{Left, CANCEL, ENGINE, GO, SETTINGS, WORK};
use std::sync::atomic::{AtomicI32, Ordering};

/// Largeur de la fenêtre ; sa hauteur suit le contenu.
const WIDTH: f32 = 640.0;
/// Hauteur de la barre du bas (boutons).
const FOOT: f32 = 52.0;

struct Part {
    bit: u32,
    title: &'static str,
    desc: &'static str,
    path: &'static str,
    size: u64,
    on: bool,
}

struct UninstallWin {
    cfg: Config,
    parts: Vec<Part>,
    hwnd: isize,
    looked: bool,
    fronted: u8,
    answer: std::sync::Arc<AtomicI32>,
    fitted: f32,              // hauteur demandée pour la fenêtre
    closing: Option<Instant>, // on a confirmé : Shirokap se ferme (depuis quand)
    leave: bool, // Shirokap est fermé : cette fenêtre peut partir aussi
    portable: bool,
    work: Option<std::sync::mpsc::Receiver<Left>>, // portable : suppression en cours
    left: Option<Left>,                            // portable : c'est fini, et ce qu'il reste
}

/// Ouvre la fenêtre et renvoie le code de sortie.
pub fn run(portable: bool) -> i32 {
    let answer = std::sync::Arc::new(AtomicI32::new(CANCEL));
    let reply = answer.clone();
    let parts: Vec<Part> = [
        (SETTINGS, "Réglages et favoris", "Garde-les si tu comptes réinstaller Shirokap.", "%APPDATA%\\Shirokap"),
        (WORK, "Miniatures et journaux", "Des fichiers de travail, que Shirokap recrée tout seul.", "%LOCALAPPDATA%\\Shirokap"),
        (ENGINE, "Moteur vidéo", "Le moteur d'OBS, téléchargé quand tu as activé la vidéo.", "%LOCALAPPDATA%\\Shirokap"),
    ]
    .into_iter()
    .filter_map(|(bit, title, desc, path)| Some(Part { bit, title, desc, path, size: crate::uninstall::size(bit)?, on: false }))
    .collect();
    // un peu plus haute que nécessaire : elle est centrée ainsi, puis raccourcie, et ses boutons restent au-dessus
    // de la barre des tâches sur un petit écran
    let height = 367.0 + 101.0 * parts.len() as f32;
    let mut viewport = egui::ViewportBuilder::default().with_inner_size([WIDTH, height]).with_resizable(false).with_maximize_button(false);
    if let Ok(i) = image::load_from_memory(include_bytes!("../../assets/logo.png")) {
        let i = i.resize_exact(64, 64, image::imageops::FilterType::Lanczos3).to_rgba8();
        viewport = viewport.with_icon(egui::IconData { rgba: i.into_raw(), width: 64, height: 64 });
    }
    let opts = eframe::NativeOptions { viewport, centered: true, ..Default::default() };
    let shown = eframe::run_native(
        tr("Désinstaller Shirokap"),
        opts,
        Box::new(move |cc| {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            let hwnd = cc
                .window_handle()
                .ok()
                .and_then(|h| match h.as_raw() {
                    RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
                    _ => None,
                })
                .unwrap_or(0);
            let cfg = Config::load();
            install_fonts(&cc.egui_ctx);
            apply_style(&cc.egui_ctx, &cfg);
            Ok(Box::new(UninstallWin { cfg, parts, hwnd, looked: false, fronted: 0, answer: reply, fitted: 0.0, closing: None, leave: false, portable, work: None, left: None }))
        }),
    );
    match shown {
        Ok(()) => answer.load(Ordering::Acquire),
        Err(e) => {
            log(&format!("the uninstall window could not open: {e}"));
            1
        }
    }
}

/// Case à cocher aux couleurs de l'appli.
fn tick(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let value = *on;
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, value, ""));
    let k = ui.ctx().animate_bool_with_time(resp.id, value, crate::motion::t(0.12));
    let v = ui.visuals();
    let acc = accent_of(v);
    let r = egui::Rect::from_center_size(rect.center(), vec2(24.0, 24.0));
    let edge = if resp.hovered() || resp.has_focus() { v.text_color() } else { v.weak_text_color() };
    ui.painter().rect_filled(r, 7.0, acc.gamma_multiply(k));
    ui.painter().rect_stroke(r, 7.0, Stroke::new(1.6_f32, edge.lerp_to_gamma(acc, k)));
    if k > 0.0 {
        ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::CHECK, FontId::proportional(16.0), on_accent(acc).gamma_multiply(k));
    }
    resp
}

impl UninstallWin {
    fn mask(&self) -> u32 {
        self.parts.iter().filter(|p| p.on).map(|p| p.bit).sum()
    }

    fn confirm(&mut self) {
        self.answer.store(GO + self.mask() as i32, Ordering::Release);
        self.closing = Some(Instant::now());
        // Shirokap se ferme comme avec « Quitter » : un enregistrement en cours est gardé
        if crate::daemon::is_running() {
            crate::common::send_to_daemon("quit");
        }
    }

    /// Dessine la fenêtre. Renvoie (désinstaller, annuler, hauteur du contenu).
    fn body(&mut self, ui: &mut egui::Ui) -> (bool, bool, f32) {
        let (mut go, mut cancel) = (false, false);
        let ended = self.left.is_some();
        let busy = self.closing.is_some();
        let area = ui.max_rect();
        let foot = egui::Rect::from_min_max(pos2(area.min.x, area.max.y - 36.0), area.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(foot).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
            if ended {
                cancel = accent_pill(ui, icons::CHECK, tr("Fermer")).clicked();
                return;
            }
            if busy {
                let what = if self.work.is_some() { tr("Suppression…") } else { tr("Fermeture de Shirokap…") };
                ui.label(egui::RichText::new(what).size(14.0).color(ui.visuals().weak_text_color()));
                ui.spinner();
                return;
            }
            let extra: u64 = self.parts.iter().filter(|p| p.on).map(|p| p.size).sum();
            let any = self.parts.iter().any(|p| p.on);
            let label = if any { trf("Désinstaller et supprimer {0}", &[&human(extra)]) } else { tr("Désinstaller").to_string() };
            go = accent_pill(ui, icons::TRASH, &label).clicked();
            cancel = ghost(ui, "", tr("Annuler")).clicked();
        });
        // petit écran : le contenu défile, les boutons restent visibles
        let top = egui::Rect::from_min_max(area.min, pos2(area.max.x, area.max.y - FOOT));
        let list = ui.scope_builder(egui::UiBuilder::new().max_rect(top), |ui| egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| if ended { self.goodbye(ui) } else { self.content(ui, busy) })).inner;
        (go, cancel, list.content_size.y + FOOT)
    }

    fn content(&mut self, ui: &mut egui::Ui, busy: bool) {
        page_head(ui, icons::TRASH, tr("Désinstaller Shirokap"), tr("Le programme va être enlevé de ce PC. Coche ce que tu veux supprimer en plus."));
        if busy {
            ui.multiply_opacity(0.5); // on a répondu : plus rien ne change
        }
        let before: Vec<bool> = self.parts.iter().map(|p| p.on).collect();
        if !self.parts.is_empty() {
            let weak = ui.visuals().weak_text_color();
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(tr("Supprimer aussi")).size(14.0).family(egui::FontFamily::Name("bold".into())).color(weak));
                if self.parts.len() > 1 {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(18.0);
                        let mut all = self.parts.iter().all(|p| p.on);
                        let mut hit = tick(ui, &mut all).changed();
                        if ui.add(egui::Label::new(egui::RichText::new(tr("Tout supprimer")).size(14.0)).sense(Sense::click())).clicked() {
                            (all, hit) = (!all, true);
                        }
                        if hit {
                            self.parts.iter_mut().for_each(|p| p.on = all);
                        }
                    });
                }
            });
            group(ui, "", |ui, rows| {
                for p in self.parts.iter_mut() {
                    row(ui, rows, tr(p.title), &format!("{}\n{}", tr(p.desc), p.path), |ui| {
                        ui.label(egui::RichText::new(human(p.size)).size(13.5).color(weak));
                        tick(ui, &mut p.on);
                    });
                }
            });
            ui.add_space(8.0);
        }
        if busy {
            self.parts.iter_mut().zip(before).for_each(|(p, on)| p.on = on);
        }
        group(ui, "", |ui, rows| self.captures_row(ui, rows, tr("Ils restent dans leur dossier, quoi que tu coches.")));
    }

    fn captures_row(&self, ui: &mut egui::Ui, rows: &mut Rows, desc: &str) {
        row(ui, rows, tr("Tes captures, GIF, vidéos et clips sont gardés"), desc, |ui| {
            if pill(ui, icons::FOLDER_OPEN, tr("Ouvrir le dossier")).clicked() {
                let _ = std::process::Command::new("explorer").arg(&self.cfg.save_dir).spawn();
            }
        });
    }

    /// Version portable : c'est fini. Dit ce qu'il reste, s'il reste quelque chose.
    fn goodbye(&self, ui: &mut egui::Ui) {
        let Some(left) = &self.left else { return };
        let sub = if left.exe { tr("Il ne reste que le programme lui-même à supprimer.") } else { tr("Le programme est dans la corbeille.") };
        page_head(ui, icons::CHECK, tr("Shirokap a été désinstallé"), sub);
        group(ui, "", |ui, rows| {
            if let (true, Some(exe)) = (left.exe, self_exe()) {
                let name = exe.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                row(ui, rows, &name, tr("Ferme cette fenêtre, puis supprime ce fichier."), |ui| {
                    if pill(ui, icons::FOLDER_OPEN, tr("Afficher dans le dossier")).clicked() {
                        let _ = std::process::Command::new("explorer").arg("/select,").arg(&exe).spawn();
                    }
                });
            }
            if left.task {
                row(ui, rows, tr("Le démarrage en administrateur est toujours là"), tr("Windows n'a pas confirmé son retrait. Tu peux supprimer la tâche « Shirokap » dans le Planificateur de tâches."), |_| {});
            }
            if left.files {
                let desc = format!("{}\n%APPDATA%\\Shirokap\n%LOCALAPPDATA%\\Shirokap", tr("Tu peux les supprimer après un redémarrage, dans ces dossiers :"));
                row(ui, rows, tr("Quelques fichiers étaient encore utilisés"), &desc, |_| {});
            }
            self.captures_row(ui, rows, "");
        });
    }
}

impl eframe::App for UninstallWin {
    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        if !self.looked {
            self.looked = true;
            let pal = palette(&self.cfg.theme);
            title_bar_look(self.hwnd, pal.dark, pal.win);
        }
        // devant les autres fenêtres : sur quelques images (elle n'est visible qu'après la première)
        if self.fronted < 4 {
            self.fronted += 1;
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            ctx.request_repaint();
        }
        if let Some(t) = self.closing {
            // en quittant, Shirokap ferme toutes ses fenêtres, celle-ci comprise : elle reste jusqu'au bout, le
            // temps qu'un enregistrement en cours soit écrit
            if ctx.input(|i| i.viewport().close_requested()) && !self.leave {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
            let closed = !crate::daemon::is_running() || t.elapsed() > Duration::from_secs(30);
            if let Some(rx) = &self.work {
                if let Ok(left) = rx.try_recv() {
                    self.left = Some(left);
                    self.closing = None;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
            } else if closed && self.portable {
                let (tx, rx) = std::sync::mpsc::channel();
                let mask = self.mask();
                std::thread::spawn(move || {
                    let _ = tx.send(crate::uninstall::remove_portable(mask));
                });
                self.work = Some(rx);
            } else if closed && !self.leave {
                self.leave = true;
                crate::common::allow_foreground(); // la suite se passe dans le désinstallateur, qui doit rester devant
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        let pal = palette(&self.cfg.theme);
        let (go, cancel, h) = egui::CentralPanel::default().frame(egui::Frame::none().fill(pal.bg).inner_margin(egui::Margin::same(20.0))).show(ctx, |ui| self.body(ui)).inner;
        // la fenêtre prend la hauteur de son contenu (selon la langue et ce qu'il y a à supprimer), sans dépasser l'écran
        let room = ctx.input(|i| i.viewport().monitor_size).map_or(1000.0, |m| m.y - 110.0);
        let want = (h + 40.0).min(room).round();
        if (want - self.fitted).abs() > 1.0 {
            self.fitted = want;
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(WIDTH, want)));
        }
        if go {
            self.confirm();
            ctx.request_repaint();
        } else if self.closing.is_none() && (cancel || ctx.input(|i| i.key_pressed(Key::Escape))) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

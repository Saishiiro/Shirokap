//! Petite fenêtre « Raccourci », ouverte depuis le menu du tray (Réglages > Raccourcis) : change un
//! raccourci sans ouvrir la galerie. Même ligne que dans Paramètres > Raccourcis (champ, « Enregistrer »,
//! « Désactiver ») ; le démon ignore ses raccourcis tant qu'elle est ouverte et les recharge ensuite.
use super::*;

/// Les raccourcis, dans l'ordre de `Keys` du démon : nom et icône.
pub(crate) const HOTKEYS: [(&str, &str); 9] = [
    ("Capture", icons::CAMERA),
    ("Zone (sélection)", icons::ZONE),
    ("Fenêtre active", icons::APP_WINDOW),
    ("Dernière zone", icons::HISTORY),
    ("Ouvrir la galerie", icons::GALLERY),
    ("Zone → presse-papiers", icons::CLIPBOARD),
    ("Pipette (couleur)", icons::PIPETTE),
    ("Zone → texte (OCR)", icons::OCR),
    ("Zone → GIF", icons::GIF),
];

/// Le champ de la config qui correspond au raccourci `idx`.
pub(crate) fn hotkey_of(c: &mut Config, idx: usize) -> &mut String {
    match idx {
        0 => &mut c.hotkey,
        1 => &mut c.hotkey_region,
        2 => &mut c.hotkey_window,
        3 => &mut c.hotkey_last_region,
        4 => &mut c.hotkey_gallery,
        5 => &mut c.hotkey_region_clip,
        6 => &mut c.hotkey_picker,
        7 => &mut c.hotkey_ocr,
        _ => &mut c.hotkey_gif,
    }
}

struct KeyWin {
    cfg: Config,
    idx: usize,
    val: String,
    rec: Option<usize>,
    hwnd: isize,
    looked: bool,
    fronted: u8,
}

pub fn run(idx: usize) {
    let idx = idx.min(HOTKEYS.len() - 1);
    let title = format!("Shirokap · {}", tr(HOTKEYS[idx].0));
    let mut viewport = egui::ViewportBuilder::default().with_inner_size([620.0, 270.0]).with_resizable(false).with_maximize_button(false);
    if let Ok(i) = image::load_from_memory(include_bytes!("../../assets/logo.png")) {
        let i = i.resize_exact(64, 64, image::imageops::FilterType::Lanczos3).to_rgba8();
        viewport = viewport.with_icon(egui::IconData { rgba: i.into_raw(), width: 64, height: 64 });
    }
    let opts = eframe::NativeOptions { viewport, centered: true, ..Default::default() };
    let _ = eframe::run_native(
        &title,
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
            let mut cfg = Config::load();
            install_fonts(&cc.egui_ctx);
            apply_style(&cc.egui_ctx, &cfg);
            let val = hotkey_of(&mut cfg, idx).clone();
            // on a cliqué pour changer ce raccourci : on écoute tout de suite les touches
            Ok(Box::new(KeyWin { cfg, idx, val, rec: Some(idx), hwnd, looked: false, fronted: 0 }))
        }),
    );
}

impl eframe::App for KeyWin {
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
        if self.rec.is_some() {
            ctx.request_repaint(); // on lit le clavier en continu pendant l'enregistrement
            match poll_hotkey() {
                Poll::Wait => {}
                Poll::Cancel => self.rec = None,
                Poll::Clear => {
                    self.val.clear();
                    self.rec = None;
                }
                Poll::Combo(c) => {
                    self.val = c;
                    self.rec = None;
                }
            }
        } else if ctx.input(|i| i.key_pressed(Key::Escape)) && !ctx.wants_keyboard_input() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        let val = normalize_hotkey(&self.val);
        let valid = val.is_empty() || val.parse::<global_hotkey::hotkey::HotKey>().is_ok();
        // déjà pris par un autre raccourci ?
        let taken = (0..HOTKEYS.len()).filter(|&i| i != self.idx).find(|&i| {
            let other = hotkey_of(&mut self.cfg, i).clone();
            !val.is_empty() && normalize_hotkey(&other).eq_ignore_ascii_case(&val)
        });
        let (mut save, mut close) = (false, false);
        let pal = palette(&self.cfg.theme);
        egui::CentralPanel::default().frame(egui::Frame::none().fill(pal.bg).inner_margin(egui::Margin::same(20.0))).show(ctx, |ui| {
            let (name, icon) = HOTKEYS[self.idx];
            page_head(ui, icon, tr(name), tr("Une touche seule (F7, Pause…) ou une combinaison (Ctrl, Alt, Shift ou Win + une touche)."));
            group(ui, "", |ui, rows| {
                hotkey_row(ui, rows, "", &mut self.val, &mut self.rec, self.idx);
            });
            if let Some(i) = taken {
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(ic(icons::ALERT, &trf("Déjà utilisé par « {0} ».", &[&tr(HOTKEYS[i].0)]))).size(13.0).color(warn(ui)));
                });
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Max), |ui| {
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let ok = valid && taken.is_none() && self.rec.is_none();
                        if ui.add_enabled_ui(ok, |ui| accent_pill(ui, icons::CHECK, tr("Valider"))).inner.clicked() {
                            save = true;
                        }
                        if ghost(ui, "", tr("Annuler")).clicked() {
                            close = true;
                        }
                    });
                });
            });
        });
        if save {
            // on repart de la config sur le disque (elle a pu changer depuis l'ouverture)
            let mut c = Config::load();
            *hotkey_of(&mut c, self.idx) = val;
            c.save();
            close = true;
        }
        if close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

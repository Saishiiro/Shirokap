use crate::common::*;
use crate::i18n::*;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Key, Rect, Stroke};
use std::{
    sync::{Arc, Mutex},
    thread::JoinHandle,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, SetForegroundWindow, SetWindowPos, SWP_NOZORDER, SWP_SHOWWINDOW,
};

/// Ce que devient la zone sélectionnée.
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// enregistrée comme capture
    Save,
    /// copiée dans le presse-papiers, sans fichier
    Clip,
    /// son texte est lu (OCR) et copié dans le presse-papiers
    Text,
}

/// Résultat de la lecture du texte, affiché quelques instants avant de fermer.
enum TextState {
    Reading,
    Done(String),
    Empty,
    NoLanguage,
    Failed,
}

struct Region {
    img: image::RgbaImage,
    origin: (i32, i32), // position de l'écran capturé sur le bureau
    placed: bool,
    tex: egui::TextureHandle,
    cfg: Config,
    title: String,
    start: Option<egui::Pos2>,
    cur: Option<egui::Pos2>,
    jobs: Arc<Mutex<Vec<JoinHandle<()>>>>,
    kind: Kind,
    /// zone choisie en mode texte, et l'état de sa lecture (partagé avec le fil qui lit)
    text_sel: Option<Rect>,
    text: Arc<Mutex<TextState>>,
    text_done: Option<std::time::Instant>,
}

/// Place la fenêtre exactement sur l'écran voulu (en pixels réels), quel que soit l'écran ou son échelle.
fn place_window(x: i32, y: i32, w: i32, h: i32) {
    let t: Vec<u16> = "Shirokap zone".encode_utf16().chain([0]).collect();
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), t.as_ptr());
        if !hwnd.is_null() {
            SetWindowPos(hwnd, std::ptr::null_mut(), x, y, w, h, SWP_NOZORDER | SWP_SHOWWINDOW);
            SetForegroundWindow(hwnd);
        }
    }
}

/// Overlay plein écran sur l'écran où se trouve le curseur : l'écran est figé, on trace un rectangle.
pub fn run(title: String, kind: Kind) {
    let Some((img, mx, my)) = monitor_shot_at_cursor() else { return }; // capture AVANT d'afficher la fenêtre
    let cfg = Config::load();
    let jobs: Arc<Mutex<Vec<JoinHandle<()>>>> = Arc::new(Mutex::new(Vec::new()));
    let j2 = jobs.clone();
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([200.0, 200.0])
            .with_decorations(false)
            .with_always_on_top()
            .with_title("Shirokap zone"),
        ..Default::default()
    };
    let _ = eframe::run_native(
        "Shirokap zone",
        opts,
        Box::new(move |cc| {
            crate::gallery::ui_kit::install_fonts(&cc.egui_ctx); // Inter + police chinoise si besoin
            let ci = egui::ColorImage::from_rgba_unmultiplied(
                [img.width() as usize, img.height() as usize],
                img.as_raw(),
            );
            let tex = cc.egui_ctx.load_texture("shot", ci, Default::default());
            Ok(Box::new(Region {
                img,
                origin: (mx, my),
                placed: false,
                tex,
                cfg,
                title,
                start: None,
                cur: None,
                jobs: j2,
                kind,
                text_sel: None,
                text: Arc::new(Mutex::new(TextState::Reading)),
                text_done: None,
            }))
        }),
    );
    // la fenêtre est fermée : on attend la fin de l'enregistrement en arrière-plan
    let handles: Vec<JoinHandle<()>> = jobs.lock().unwrap().drain(..).collect();
    for h in handles {
        let _ = h.join();
    }
}

impl Region {
    fn save(&mut self, sel: Rect, full: Rect) {
        let (iw, ih) = (self.img.width(), self.img.height());
        let (sx, sy) = (iw as f32 / full.width(), ih as f32 / full.height());
        let x = (((sel.min.x - full.min.x) * sx).round().max(0.0) as u32).min(iw - 1);
        let y = (((sel.min.y - full.min.y) * sy).round().max(0.0) as u32).min(ih - 1);
        let w = ((sel.width() * sx).round() as u32).clamp(1, iw - x);
        let h = ((sel.height() * sy).round() as u32).clamp(1, ih - y);
        let crop = image::imageops::crop_imm(&self.img, x, y, w, h).to_image();
        if self.kind == Kind::Text {
            // on lit le texte dans un fil à part ; la fenêtre affiche le résultat puis se ferme
            let state = self.text.clone();
            std::thread::spawn(move || {
                let r = match crate::ocr::read_text(&crop) {
                    Ok(t) if t.trim().is_empty() => TextState::Empty,
                    Ok(t) => {
                        copy_text(&t);
                        TextState::Done(t)
                    }
                    Err(crate::ocr::OcrError::NoLanguage) => {
                        log("text recognition: no OCR language installed in Windows");
                        TextState::NoLanguage
                    }
                    Err(crate::ocr::OcrError::Failed(e)) => {
                        log(&format!("text recognition failed: {e}"));
                        TextState::Failed
                    }
                };
                if let Ok(mut s) = state.lock() {
                    *s = r;
                }
            });
            return;
        }
        save_last_region(x, y, w, h, self.origin.0, self.origin.1);
        let (cfg, title, clip) = (self.cfg.clone(), self.title.clone(), self.kind == Kind::Clip);
        let handle = std::thread::spawn(move || {
            if clip {
                copy_to_clipboard(&crop);
            } else {
                if let Some(path) = finish(&cfg, crop, &title) {
                    show_preview(&cfg, &path);
                }
            }
        });
        self.jobs.lock().unwrap().push(handle);
    }
}

impl eframe::App for Region {
    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        if !self.placed {
            self.placed = true;
            place_window(self.origin.0, self.origin.1, self.img.width() as i32, self.img.height() as i32);
            ctx.request_repaint();
        }
        // mode texte, zone choisie : on montre la lecture puis son résultat, et on ferme
        if let Some(sel) = self.text_sel {
            self.text_result(ctx, sel);
            return;
        }
        ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
        let (pressed, down, released, pos, esc, cancel) = ctx.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.primary_released(),
                i.pointer.interact_pos(),
                i.key_pressed(Key::Escape),
                i.pointer.secondary_clicked(),
            )
        });
        if esc || cancel {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        let full = ctx.screen_rect();
        if pressed {
            self.start = pos;
            self.cur = pos;
        } else if down {
            self.cur = pos.or(self.cur);
        }
        if released {
            if let (Some(a), Some(b)) = (self.start, self.cur) {
                let sel = Rect::from_min_max(a.min(b), a.max(b));
                if sel.width() > 6.0 && sel.height() > 6.0 {
                    self.save(sel, full);
                    if self.kind == Kind::Text {
                        self.text_sel = Some(sel);
                        ctx.request_repaint();
                    } else {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    return;
                }
            }
            self.start = None;
            self.cur = None;
        }

        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
            let p = ui.painter();
            p.image(self.tex.id(), full, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            let dim = Color32::from_black_alpha(130);
            match (self.start, self.cur) {
                (Some(a), Some(b)) => {
                    let s = Rect::from_min_max(a.min(b), a.max(b));
                    p.rect_filled(Rect::from_min_max(full.min, pos2(full.max.x, s.min.y)), 0.0, dim);
                    p.rect_filled(Rect::from_min_max(pos2(full.min.x, s.max.y), full.max), 0.0, dim);
                    p.rect_filled(Rect::from_min_max(pos2(full.min.x, s.min.y), pos2(s.min.x, s.max.y)), 0.0, dim);
                    p.rect_filled(Rect::from_min_max(pos2(s.max.x, s.min.y), pos2(full.max.x, s.max.y)), 0.0, dim);
                    p.rect_stroke(s, 0.0, Stroke::new(1.5_f32, Color32::WHITE));
                    let w = (s.width() * self.img.width() as f32 / full.width()).round();
                    let h = (s.height() * self.img.height() as f32 / full.height()).round();
                    let (at, al) = if s.min.y > 26.0 {
                        (s.min - vec2(0.0, 4.0), Align2::LEFT_BOTTOM)
                    } else {
                        (s.min + vec2(6.0, 6.0), Align2::LEFT_TOP)
                    };
                    p.text(at, al, format!("{w} × {h}"), FontId::proportional(15.0), Color32::WHITE);
                }
                _ => {
                    p.rect_filled(full, 0.0, dim);
                    p.text(
                        full.center_top() + vec2(0.0, 48.0),
                        Align2::CENTER_TOP,
                        match self.kind {
                            Kind::Clip => tr("Zone vers le presse-papiers  ·  Échap ou clic droit pour annuler"),
                            Kind::Text => tr("Sélectionne le texte à copier  ·  Échap ou clic droit pour annuler"),
                            Kind::Save => tr("Glisse pour sélectionner  ·  Échap ou clic droit pour annuler"),
                        },
                        FontId::proportional(22.0),
                        Color32::WHITE,
                    );
                }
            }
        });
    }
}

impl Region {
    /// Mode texte : l'écran figé, la zone choisie, et une carte « Lecture du texte… » puis le résultat.
    /// La fenêtre se ferme toute seule peu après, ou tout de suite au clic ou à une touche.
    fn text_result(&mut self, ctx: &egui::Context, sel: Rect) {
        let full = ctx.screen_rect();
        let (msg, sub, ok, wait) = match &*self.text.lock().unwrap() {
            TextState::Reading => (tr("Lecture du texte…").to_string(), String::new(), true, None),
            TextState::Done(t) => {
                let n = t.chars().filter(|c| !c.is_whitespace()).count();
                let first: String = t.lines().next().unwrap_or("").chars().take(60).collect();
                (trf("Texte copié · {0} caractère(s)", &[&n]), first, true, Some(1.6))
            }
            TextState::Empty => (tr("Aucun texte trouvé dans cette zone").to_string(), String::new(), false, Some(2.2)),
            TextState::NoLanguage => (
                tr("Aucune langue de reconnaissance de texte n'est installée dans Windows").to_string(),
                tr("Paramètres Windows > Heure et langue > Langue et région : ajoute une langue, ou la « reconnaissance optique de caractères » dans les options d'une langue.").to_string(),
                false,
                Some(5.0),
            ),
            TextState::Failed => (tr("La lecture du texte a échoué (voir le journal)").to_string(), String::new(), false, Some(3.0)),
        };
        // résultat affiché : fermeture après un délai, ou tout de suite au clic ou à une touche
        if let Some(secs) = wait {
            let t0 = *self.text_done.get_or_insert_with(std::time::Instant::now);
            let skip = ctx.input(|i| i.pointer.any_click() || !i.keys_down.is_empty());
            if skip || t0.elapsed().as_secs_f32() >= secs {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
            let p = ui.painter();
            p.image(self.tex.id(), full, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            let dim = Color32::from_black_alpha(130);
            p.rect_filled(Rect::from_min_max(full.min, pos2(full.max.x, sel.min.y)), 0.0, dim);
            p.rect_filled(Rect::from_min_max(pos2(full.min.x, sel.max.y), full.max), 0.0, dim);
            p.rect_filled(Rect::from_min_max(pos2(full.min.x, sel.min.y), pos2(sel.min.x, sel.max.y)), 0.0, dim);
            p.rect_filled(Rect::from_min_max(pos2(sel.max.x, sel.min.y), pos2(full.max.x, sel.max.y)), 0.0, dim);
            let accent = if ok { Color32::from_rgb(34, 197, 94) } else { Color32::from_rgb(251, 191, 36) };
            p.rect_stroke(sel, 0.0, Stroke::new(2.0_f32, if wait.is_some() { accent } else { Color32::WHITE }));
            // la carte : sous la zone si la place le permet, sinon au-dessus
            let title = p.layout_no_wrap(msg, FontId::proportional(17.0), Color32::WHITE);
            let detail = (!sub.is_empty()).then(|| p.layout(sub, FontId::proportional(13.5), Color32::from_gray(200), 520.0));
            let w = title.size().x.max(detail.as_ref().map(|d| d.size().x).unwrap_or(0.0)) + 32.0;
            let h = title.size().y + detail.as_ref().map(|d| d.size().y + 6.0).unwrap_or(0.0) + 24.0;
            let x = (sel.center().x - w / 2.0).clamp(full.min.x + 12.0, (full.max.x - w - 12.0).max(full.min.x + 12.0));
            let y = if sel.max.y + 12.0 + h < full.max.y - 12.0 { sel.max.y + 12.0 } else { (sel.min.y - 12.0 - h).max(full.min.y + 12.0) };
            let card = Rect::from_min_size(pos2(x, y), vec2(w, h));
            p.rect_filled(card, 12.0, Color32::from_rgba_unmultiplied(24, 24, 27, 240));
            p.rect_stroke(card, 12.0, Stroke::new(1.0_f32, accent.gamma_multiply(0.7)));
            let mut at = card.min + vec2(16.0, 12.0);
            let th = title.size().y;
            p.galley(at, title, Color32::WHITE);
            at.y += th + 6.0;
            if let Some(d) = detail {
                p.galley(at, d, Color32::from_gray(200));
            }
        });
    }
}

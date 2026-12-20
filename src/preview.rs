//! Aperçu flottant après une capture : une vignette dans le coin bas-droit de l'écran, quelques
//! secondes, avec Copier, Annoter, Épingler et Supprimer. Activé dans Paramètres > Capture (et dans
//! Paramètres > Vidéo pour les clips et les vidéos : leur vignette, avec Copier, Lire, Dossier,
//! Supprimer).
//! Elle ne prend pas le focus en apparaissant, n'apparaît pas dans les captures suivantes, se met en
//! pause quand la souris passe dessus, et un nouvel aperçu remplace l'ancien.
use crate::common::*;
use crate::gallery::ui_kit::{accent, apply_style, install_fonts, palette, Pal};
use crate::i18n::*;
use crate::icons;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Temps d'affichage, en secondes (en pause tant que la souris est dessus).
const SHOW: f32 = 6.0;
/// Largeur de la fenêtre, en points.
const W: f32 = 300.0;
const PAD: f32 = 8.0;
const BTN_H: f32 = 50.0;

struct Preview {
    path: PathBuf,
    img: image::RgbaImage,
    tex: egui::TextureHandle,
    thumb_h: f32,
    hwnd: isize,
    placed: u8,
    left: f32,      // secondes restantes
    last: Instant,  // dernière image affichée (pour décompter le temps)
    check: Instant, // dernière vérification qu'aucun aperçu plus récent n'a pris la place
    pid: String,
    confirm_delete: bool,
    copied: Option<Instant>,
    pal: Pal,
    acc: Color32,
    anim: Option<crate::gifplay::GifPlayer>, // GIF : la vignette est animée
    dur: Option<f64>,                         // vidéo : sa durée (notée avec la vignette)
}

pub fn run(path: String) {
    // une vidéo : sa vignette (faite par l'enregistreur juste après le clip)
    let video = is_video(std::path::Path::new(&path));
    let src = if video {
        let tp = thumb_path(std::path::Path::new(&path));
        if !tp.exists() {
            crate::vdec::make_thumb(std::path::Path::new(&path));
        }
        tp
    } else {
        PathBuf::from(&path)
    };
    let Ok(img) = image::open(&src) else { return };
    let img = img.to_rgba8();
    let pid = std::process::id().to_string();
    let _ = std::fs::write(preview_pid_path(), &pid); // un aperçu plus ancien se fermera en le voyant
    let aspect = img.width().max(1) as f32 / img.height().max(1) as f32;
    let thumb_h = ((W - 2.0 * PAD) / aspect).clamp(80.0, 220.0);
    let h = PAD + thumb_h + PAD + BTN_H + PAD;
    let cfg = Config::load();
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([W, h])
            .with_position(pos2(-32000.0, -32000.0)) // placée ensuite dans le coin, en vrais pixels
            .with_decorations(false)
            .with_resizable(false)
            .with_always_on_top()
            .with_active(false) // ne prend pas le focus en apparaissant
            .with_taskbar(false)
            .with_title("Shirokap preview"),
        ..Default::default()
    };
    let _ = eframe::run_native(
        "Shirokap preview",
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
            install_fonts(&cc.egui_ctx);
            apply_style(&cc.egui_ctx, &cfg);
            let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
            let tex = cc.egui_ctx.load_texture("preview", ci, egui::TextureOptions::LINEAR);
            let anim = if video { None } else { crate::gifplay::GifPlayer::open(std::path::Path::new(&path)) };
            Ok(Box::new(Preview {
                anim,
                dur: if video { crate::vdec::duration(std::path::Path::new(&path)) } else { None },
                path: PathBuf::from(path),
                img,
                tex,
                thumb_h,
                hwnd,
                placed: 0,
                left: SHOW,
                last: Instant::now(),
                check: Instant::now(),
                pid,
                confirm_delete: false,
                copied: None,
                pal: palette(&cfg.theme),
                acc: accent(&cfg),
            }))
        }),
    );
}

/// Place la fenêtre dans le coin bas-droit de la zone de travail de l'écran où se trouve la souris,
/// devant les autres, sans l'activer ; coins arrondis et absente des captures si Windows le permet.
fn place(hwnd: isize, w: f32, h: f32) {
    use windows_sys::Win32::{
        Foundation::POINT,
        Graphics::{
            Dwm::DwmSetWindowAttribute,
            Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST},
        },
        UI::WindowsAndMessaging::{
            GetCursorPos, SetWindowDisplayAffinity, SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW, WDA_EXCLUDEFROMCAPTURE,
        },
    };
    if hwnd == 0 {
        return;
    }
    unsafe {
        let mut p = POINT { x: 0, y: 0 };
        GetCursorPos(&mut p);
        let mon = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(mon, &mut mi) == 0 {
            return;
        }
        let r = mi.rcWork;
        let (w, h) = (w.round() as i32, h.round() as i32);
        let margin = 16;
        let hw = hwnd as _;
        SetWindowDisplayAffinity(hw, WDA_EXCLUDEFROMCAPTURE);
        let round: u32 = 2; // DWMWCP_ROUND (Windows 11)
        DwmSetWindowAttribute(hw, 33, &round as *const u32 as _, 4); // DWMWA_WINDOW_CORNER_PREFERENCE
        SetWindowPos(hw, HWND_TOPMOST, r.right - w - margin, r.bottom - h - margin, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
}

/// Bouton de l'aperçu : icône au-dessus, libellé dessous. `danger` : rouge (suppression).
fn action(ui: &mut egui::Ui, rect: Rect, icon: &str, label: &str, danger: bool, pal: &Pal) -> egui::Response {
    let resp = ui.interact(rect, ui.id().with(("act", label)), Sense::click());
    let hov = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), crate::motion::t(0.12));
    let red = if pal.dark { Color32::from_rgb(248, 113, 113) } else { Color32::from_rgb(185, 28, 28) };
    let fg = if danger { red } else { pal.text };
    let p = ui.painter();
    let fill = if danger { red.gamma_multiply(0.10 + 0.12 * hov) } else { pal.button.lerp_to_gamma(pal.hover, hov) };
    p.rect_filled(rect, 10.0, fill);
    p.text(rect.center() - vec2(0.0, 9.0), Align2::CENTER_CENTER, icon, FontId::proportional(17.0), fg);
    p.text(rect.center() + vec2(0.0, 12.0), Align2::CENTER_CENTER, label, FontId::proportional(12.0), fg);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

impl eframe::App for Preview {
    fn clear_color(&self, _v: &egui::Visuals) -> [f32; 4] {
        self.pal.bg.to_normalized_gamma_f32()
    }

    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        // placement dans le coin, en vrais pixels (sur les premières images : la taille réelle n'est
        // connue qu'avec l'échelle de l'écran)
        if self.placed < 3 {
            self.placed += 1;
            let ppp = ctx.pixels_per_point();
            place(self.hwnd, W * ppp, (PAD + self.thumb_h + PAD + BTN_H + PAD) * ppp);
        }
        // un aperçu plus récent a pris la place : on se ferme
        if self.check.elapsed() >= Duration::from_millis(250) {
            self.check = Instant::now();
            if std::fs::read_to_string(preview_pid_path()).map(|s| s.trim() != self.pid).unwrap_or(false) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
        }
        // décompte, en pause tant que la souris est dessus
        let hovered = ctx.input(|i| i.pointer.hover_pos().is_some());
        let dt = self.last.elapsed().as_secs_f32().min(0.5);
        self.last = Instant::now();
        if !hovered {
            self.left -= dt;
        }
        if self.left <= 0.0 || ctx.input(|i| i.pointer.secondary_clicked()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(50));
        if let Some(a) = self.anim.as_mut() {
            a.tick(&mut self.tex, ctx, egui::TextureOptions::LINEAR);
        }

        let (mut close, mut cmd): (bool, Option<String>) = (false, None);
        let pal = self.pal;
        egui::CentralPanel::default().frame(egui::Frame::none().fill(pal.bg)).show(ctx, |ui| {
            let full = ui.max_rect();
            let p = ui.painter().clone();
            p.rect_stroke(full.shrink(0.5), 8.0, Stroke::new(1.0_f32, pal.line));
            // la vignette, cadrée sans déformation ; un clic l'ouvre dans la galerie
            let area = Rect::from_min_size(full.min + vec2(PAD, PAD), vec2(W - 2.0 * PAD, self.thumb_h));
            let isz = vec2(self.img.width() as f32, self.img.height() as f32);
            let k = (area.width() / isz.x).min(area.height() / isz.y);
            let r = Rect::from_center_size(area.center(), isz * k);
            p.rect_filled(area, 8.0, pal.win);
            p.image(self.tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            let open = ui.interact(area, ui.id().with("thumb"), Sense::click());
            if open.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                p.rect_stroke(area, 8.0, Stroke::new(1.5_f32, self.acc));
            }
            let video = is_video(&self.path);
            if video {
                // vidéo : bouton lecture au centre, durée en bas à droite, « Clip » en haut à gauche
                let c = area.center();
                p.circle_filled(c, 22.0, Color32::from_black_alpha(if open.hovered() { 190 } else { 150 }));
                p.text(c + vec2(1.5, 0.0), Align2::CENTER_CENTER, icons::PLAY, FontId::proportional(18.0), Color32::WHITE);
                let bold = FontId::new(11.5, egui::FontFamily::Name("bold".into()));
                if let Some(d) = self.dur {
                    let g = p.layout_no_wrap(crate::vidcfg::clock(d.round() as u64), bold.clone(), Color32::WHITE);
                    let tag = Rect::from_min_size(area.max - g.size() - vec2(20.0, 14.0), g.size() + vec2(12.0, 6.0));
                    p.rect_filled(tag, 6.0, Color32::from_black_alpha(170));
                    p.galley(tag.min + vec2(6.0, 3.0), g, Color32::WHITE);
                }
                if is_clip(&self.path) {
                    let fg = crate::picker::on_accent(self.acc);
                    let g = p.layout_no_wrap("Clip".into(), bold, fg);
                    let tag = Rect::from_min_size(area.min + vec2(8.0, 8.0), g.size() + vec2(12.0, 6.0));
                    p.rect_filled(tag, 6.0, self.acc);
                    p.galley(tag.min + vec2(6.0, 3.0), g, fg);
                }
            }
            if open.clicked() {
                // une vidéo s'ouvre dans la visionneuse de la galerie
                cmd = Some(if video { format!("edit:{}", self.path.display()) } else { "gallery".into() });
            }
            // bouton fermer, en haut à droite de la vignette
            let xr = Rect::from_center_size(area.right_top() + vec2(-16.0, 16.0), vec2(24.0, 24.0));
            let x = ui.interact(xr, ui.id().with("close"), Sense::click());
            p.circle_filled(xr.center(), 12.0, Color32::from_black_alpha(if x.hovered() { 200 } else { 140 }));
            p.text(xr.center(), Align2::CENTER_CENTER, icons::CLOSE, FontId::proportional(13.0), Color32::WHITE);
            if x.clicked() {
                close = true;
            }
            // les actions
            let y0 = area.max.y + PAD;
            let gap = 6.0;
            let bw = (W - 2.0 * PAD - 3.0 * gap) / 4.0;
            let cell = |i: usize| Rect::from_min_size(pos2(full.min.x + PAD + i as f32 * (bw + gap), y0), vec2(bw, BTN_H));
            let copied = self.copied.is_some_and(|t| t.elapsed() < Duration::from_millis(1500));
            let (ci, cl) = if copied { (icons::CHECK, tr("Copiée")) } else { (icons::COPY, tr("Copier")) };
            let gif = is_gif(&self.path);
            if action(ui, cell(0), ci, cl, false, &pal).clicked() {
                if gif || video {
                    copy_files(std::slice::from_ref(&self.path)); // en fichier : il reste animé une fois collé
                } else {
                    copy_to_clipboard(&self.img);
                }
                self.copied = Some(Instant::now());
                self.left = self.left.max(2.0);
            }
            if video {
                // une vidéo : la lire dans la galerie, ou montrer son dossier
                if action(ui, cell(1), icons::PLAY, tr("Lire"), false, &pal).clicked() {
                    cmd = Some(format!("edit:{}", self.path.display()));
                }
                if action(ui, cell(2), icons::FOLDER_OPEN, tr("Dossier"), false, &pal).clicked() {
                    let _ = std::process::Command::new("explorer").arg("/select,").arg(&self.path).spawn();
                    close = true;
                }
            } else if gif {
                // un GIF : on peut le modifier (couper, vitesse, recadrer…) ou montrer son dossier
                if action(ui, cell(1), icons::GIF, tr("Modifier"), false, &pal).clicked() {
                    cmd = Some(format!("edit:{}", self.path.display()));
                }
                if action(ui, cell(2), icons::FOLDER_OPEN, tr("Dossier"), false, &pal).clicked() {
                    let _ = std::process::Command::new("explorer").arg("/select,").arg(&self.path).spawn();
                    close = true;
                }
            } else {
                if action(ui, cell(1), icons::ANNOTATE, tr("Annoter"), false, &pal).clicked() {
                    cmd = Some(format!("edit:{}", self.path.display()));
                }
                if action(ui, cell(2), icons::PIN, tr("Épingler"), false, &pal).clicked() {
                    let s = self.path.display().to_string();
                    let _ = spawn_self(&["--pin", s.as_str()]);
                    close = true;
                }
            }
            // supprimer : un second clic confirme (la capture part dans la corbeille de Windows)
            let (di, dl) = if self.confirm_delete { (icons::ALERT, tr("Confirmer ?")) } else { (icons::TRASH, tr("Supprimer")) };
            if action(ui, cell(3), di, dl, true, &pal).clicked() {
                if self.confirm_delete {
                    if trash::delete(&self.path).is_ok() {
                        let _ = std::fs::remove_file(thumb_path(&self.path));
                    }
                    close = true;
                } else {
                    self.confirm_delete = true;
                    self.left = self.left.max(3.0);
                }
            }
            // temps restant : une fine barre en bas
            let frac = (self.left / SHOW).clamp(0.0, 1.0);
            let bar = Rect::from_min_size(pos2(full.min.x + 8.0, full.max.y - 3.0), vec2((full.width() - 16.0) * frac, 2.0));
            p.rect_filled(bar, 1.0, self.acc.gamma_multiply(if hovered { 0.35 } else { 0.8 }));
        });
        if let Some(c) = cmd {
            send_to_daemon(&c);
            close = true;
        }
        if close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

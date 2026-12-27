//! Petite notification discrète (clip gardé, enregistrement démarré ou terminé, problème) : une
//! pilule en haut de l'écran où se trouve la souris, quelques secondes. Elle ne prend pas le focus,
//! laisse passer les clics (un jeu en cours n'est pas dérangé), n'apparaît pas dans les vidéos ni les
//! captures, et une nouvelle notification remplace la précédente.
use crate::common::*;
use crate::gallery::ui_kit::{accent, apply_style, install_fonts, palette, Pal};
use crate::icons;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Stroke};
use std::time::{Duration, Instant};

/// Temps d'affichage complet, apparition et disparition comprises (secondes).
const SHOW: f32 = 3.2;
const IN: f32 = 0.28;
const OUT: f32 = 0.4;
/// Espace transparent autour de la pilule (ombre).
const MARGIN: f32 = 16.0;
const H: f32 = 52.0;

fn pid_path() -> std::path::PathBuf {
    data_local_dir().join("toast.pid")
}

struct Toast {
    kind: String,
    title: String,
    sub: String,
    pal: Pal,
    acc: Color32,
    hwnd: isize,
    size: (f32, f32),
    placed: u8,
    start: Instant,
    check: Instant,
    pid: String,
}

/// Largeur de la pilule pour ces textes, estimée avant d'avoir les polices (mesurée ensuite).
fn pill_w(title: &str, sub: &str) -> f32 {
    let t = title.chars().count() as f32 * 7.6;
    let s = sub.chars().count() as f32 * 6.6;
    (14.0 + 32.0 + 12.0 + t.max(s) + 22.0).clamp(220.0, 460.0)
}

/// `kind` : « ok », « rec », « err », « info » ou « count » (3, 2, 1 à la place de l'icône).
pub fn run(kind: String, title: String, sub: String) {
    let pid = std::process::id().to_string();
    let _ = std::fs::write(pid_path(), &pid);
    let cfg = Config::load();
    let size = (pill_w(&title, &sub) + 2.0 * MARGIN, H + 2.0 * MARGIN);
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([size.0, size.1])
            .with_position(pos2(-32000.0, -32000.0)) // placée ensuite, en vrais pixels
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_always_on_top()
            .with_active(false)
            .with_mouse_passthrough(true)
            .with_taskbar(false)
            .with_title("Shirokap notification"),
        ..Default::default()
    };
    let _ = eframe::run_native(
        "Shirokap notification",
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
            Ok(Box::new(Toast {
                kind,
                title,
                sub,
                pal: palette(&cfg.theme),
                acc: accent(&cfg),
                hwnd,
                size,
                placed: 0,
                start: Instant::now(),
                check: Instant::now(),
                pid,
            }))
        }),
    );
}

/// En haut, au milieu de l'écran où se trouve la souris (celui du jeu en plein écran), devant les
/// autres fenêtres, sans l'activer ; absente des captures et des vidéos.
fn place(hwnd: isize, w: f32, h: f32) {
    use windows_sys::Win32::{
        Foundation::POINT,
        Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST},
        UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetLayeredWindowAttributes, SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW,
            WDA_EXCLUDEFROMCAPTURE, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
        },
    };
    if hwnd == 0 {
        return;
    }
    unsafe {
        let (x, y) = cursor_pos();
        let mon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(mon, &mut mi) == 0 {
            return;
        }
        let r = mi.rcMonitor;
        let (w, h) = (w.round() as i32, h.round() as i32);
        let hw = hwnd as _;
        // les clics passent au travers (fenêtre « layered ») : Windows ne montre une telle fenêtre
        // qu'une fois ses attributs donnés, sinon elle reste invisible. Sans couleur clé ni opacité
        // imposée, la transparence de la pilule (ombre, bords arrondis) est gardée.
        let ex = GetWindowLongPtrW(hw, GWL_EXSTYLE) as u32;
        SetWindowLongPtrW(hw, GWL_EXSTYLE, (ex | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW) as isize);
        if SetLayeredWindowAttributes(hw, 0, 0, 0) == 0 {
            log("toast: SetLayeredWindowAttributes failed");
        }
        SetWindowDisplayAffinity(hw, WDA_EXCLUDEFROMCAPTURE);
        SetWindowPos(hw, HWND_TOPMOST, r.left + (r.right - r.left - w) / 2, r.top + 6, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
}

impl eframe::App for Toast {
    fn clear_color(&self, _v: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        if self.placed == 0 {
            // largeur exacte, mesurée avec les vraies polices
            let w = |t: &str, f: FontId| ctx.fonts(|fo| fo.layout_no_wrap(t.to_owned(), f, Color32::WHITE).size().x);
            let text = w(&self.title, FontId::new(14.5, egui::FontFamily::Name("bold".into()))).max(w(&self.sub, FontId::proportional(12.5)));
            let need = (10.0 + 32.0 + 12.0 + text + 22.0).clamp(200.0, 520.0) + 2.0 * MARGIN;
            if (need - self.size.0).abs() > 1.0 {
                self.size.0 = need;
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(self.size.0, self.size.1)));
            }
        }
        if self.placed < 3 {
            self.placed += 1;
            let ppp = ctx.pixels_per_point();
            place(self.hwnd, self.size.0 * ppp, self.size.1 * ppp);
        }
        // une notification plus récente a pris la place
        if self.check.elapsed() >= Duration::from_millis(200) {
            self.check = Instant::now();
            if std::fs::read_to_string(pid_path()).map(|s| s.trim() != self.pid).unwrap_or(false) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
        }
        let t = self.start.elapsed().as_secs_f32();
        if t >= SHOW {
            if std::fs::read_to_string(pid_path()).is_ok_and(|s| s.trim() == self.pid) {
                let _ = std::fs::remove_file(pid_path());
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        // entrée : glisse vers le bas en apparaissant ; sortie : remonte en s'effaçant (animations
        // désactivées : là d'un coup, fixe, et l'image n'est refaite que pour surveiller la suivante)
        let off = crate::motion::off();
        ctx.request_repaint_after(Duration::from_millis(if off { 200 } else { 16 }));
        let (k_in, k_out) = if off { (1.0, 1.0) } else { (crate::gallery::ease_out((t / IN).min(1.0)), ((SHOW - t) / OUT).clamp(0.0, 1.0)) };
        let alpha = k_in.min(k_out);
        let dy = -12.0 * (1.0 - k_in) - 8.0 * (1.0 - k_out);
        let kind = if self.kind == "count" { 3u32.saturating_sub(t as u32).max(1).to_string() } else { self.kind.clone() };
        let (title, sub, pal, acc) = (self.title.clone(), self.sub.clone(), self.pal, self.acc);
        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
            let r = ui.max_rect().shrink(MARGIN).translate(vec2(0.0, dy));
            paint(ui.painter(), r, &kind, &title, &sub, &pal, acc, if off { 0.0 } else { t }, alpha);
        });
    }
}

/// La pilule : pastille de couleur avec l'icône (un halo qui respire pour un enregistrement), titre et
/// détail. `t` : secondes depuis l'apparition, `alpha` : opacité.
#[allow(clippy::too_many_arguments)]
pub fn paint(p: &egui::Painter, r: egui::Rect, kind: &str, title: &str, sub: &str, pal: &Pal, acc: Color32, t: f32, alpha: f32) {
    let mut p = p.clone();
    p.multiply_opacity(alpha);
    let (color, icon) = match kind {
        "ok" => (Color32::from_rgb(34, 197, 94), icons::CHECK),
        "rec" => (Color32::from_rgb(239, 68, 68), icons::RECORD),
        "err" => (crate::gallery::ui_kit::warn_col(true), icons::ALERT),
        "3" | "2" | "1" => (Color32::from_rgb(239, 68, 68), kind),
        _ => (acc, icons::INFO),
    };
    let shadow = egui::epaint::Shadow { offset: vec2(0.0, 5.0), blur: 18.0, spread: 0.0, color: Color32::from_black_alpha(if pal.dark { 110 } else { 50 }) };
    p.add(shadow.as_shape(r, H / 2.0));
    p.rect_filled(r, H / 2.0, pal.bg);
    p.rect_stroke(r, H / 2.0, Stroke::new(1.0_f32, pal.line));
    let c = pos2(r.min.x + 10.0 + 16.0, r.center().y);
    if kind == "rec" {
        let pulse = 0.5 + 0.5 * (t * 4.0).sin();
        p.circle_filled(c, 16.0 + 4.0 * pulse, color.gamma_multiply(0.25 * (1.0 - pulse) + 0.1));
    }
    p.circle_filled(c, 16.0, color);
    let fg = if kind == "err" { Color32::from_rgb(40, 28, 0) } else { crate::picker::on_accent(color) };
    p.text(c, Align2::CENTER_CENTER, icon, FontId::proportional(16.0), fg);
    let x = c.x + 16.0 + 12.0;
    let bold = FontId::new(14.5, egui::FontFamily::Name("bold".into()));
    if sub.is_empty() {
        p.text(pos2(x, r.center().y), Align2::LEFT_CENTER, title, bold, pal.text);
    } else {
        p.text(pos2(x, r.center().y - 9.0), Align2::LEFT_CENTER, title, bold, pal.text);
        p.text(pos2(x, r.center().y + 10.0), Align2::LEFT_CENTER, sub, FontId::proportional(12.5), pal.text.gamma_multiply(0.62));
    }
}

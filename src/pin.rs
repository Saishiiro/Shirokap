use eframe::egui::{self, pos2, vec2, Align2, Color32, CursorIcon, FontId, Key, Pos2, Rect, Stroke, ViewportCommand};

/// Paliers de taille pour + et −, en % de la taille réelle de la capture.
const STEPS: [f32; 18] = [10., 15., 20., 25., 33., 50., 67., 75., 90., 100., 110., 125., 150., 175., 200., 250., 300., 400.];

/// Rectangle à l'écran en pixels : gauche, haut, droite, bas.
type Px = (i32, i32, i32, i32);

/// Redimensionnement en cours par un bord ou un coin (en pixels d'écran).
struct Resize {
    cursor: (i32, i32), // souris au début
    rect: Px,           // fenêtre au début
    extra: (i32, i32),  // bordure invisible éventuelle de la fenêtre autour de l'image
    scale: f32,
    dir: (i8, i8), // bord saisi : -1 gauche / haut, 1 droite / bas, 0 aucun
}

/// Ce que la pastille affiche un instant : la taille, l'opacité, ou « Copiée ».
#[derive(Clone, Copy, PartialEq)]
enum Badge {
    Size,
    Opacity,
    Copied,
}

struct Pin {
    path: String,
    tex: egui::TextureHandle,
    size: egui::Vec2,
    scale: f32, // taille affichée = size × scale, en points
    start: f32, // taille de départ, pour y revenir
    hwnd: isize,
    eco: Option<bool>, // mode efficacité en cours (vrai quand la fenêtre n'a pas le focus)
    resize: Option<Resize>,
    last_press: f64, // pour reconnaître le double-clic
    badge: Badge,
    badge_at: f64, // dernier changement : la pastille s'affiche un instant
    opacity: f32,  // 1 = opaque ; plus bas, on voit à travers (calque posé sur une autre appli)
    layered: bool, // fenêtre déjà rendue transparente (WS_EX_LAYERED)
    anim: Option<crate::gifplay::GifPlayer>, // GIF épinglé : il reste animé
}

/// Fenêtre flottante, toujours au premier plan, qui affiche une capture (référence, carte, tuto…).
/// Glisser = déplacer · bords, coins ou molette = taille · Ctrl + molette = opacité · double-clic =
/// taille réelle · + / − par paliers · Ctrl+C = copier · clic droit ou Échap = fermer.
pub fn run(path: String) {
    let Ok(img) = image::open(&path) else { return };
    let img = img.to_rgba8();
    let size = egui::vec2(img.width() as f32, img.height() as f32);
    let scale = (640.0 / size.x.max(size.y)).min(1.0);
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(size * scale)
            .with_decorations(false)
            .with_always_on_top()
            .with_title("Shirokap pin"),
        ..Default::default()
    };
    let file = path.clone();
    let _ = eframe::run_native(
        "Shirokap pin",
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
            // Ctrl + et Ctrl − changent la taille de l'image, pas le zoom de l'interface
            cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
            let ci = egui::ColorImage::from_rgba_unmultiplied(
                [img.width() as usize, img.height() as usize],
                img.as_raw(),
            );
            let tex = cc.egui_ctx.load_texture("pin", ci, Default::default());
            Ok(Box::new(Pin {
                path: file,
                tex,
                size,
                scale,
                start: scale,
                hwnd,
                eco: None,
                resize: None,
                last_press: -1.0,
                badge: Badge::Size,
                badge_at: -10.0,
                opacity: 1.0,
                layered: false,
                anim: crate::gifplay::GifPlayer::open(std::path::Path::new(&path)),
            }))
        }),
    );
}

/// Position de la souris à l'écran, en pixels.
fn cursor() -> (i32, i32) {
    use windows_sys::Win32::{Foundation::POINT, UI::WindowsAndMessaging::GetCursorPos};
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

/// Rectangle de la fenêtre à l'écran (pixels), et l'écart avec la zone où l'image est dessinée.
fn window_rect(hwnd: isize) -> Option<(Px, (i32, i32))> {
    use windows_sys::Win32::{
        Foundation::RECT,
        UI::WindowsAndMessaging::{GetClientRect, GetWindowRect},
    };
    if hwnd == 0 {
        return None;
    }
    unsafe {
        let (mut w, mut c): (RECT, RECT) = (std::mem::zeroed(), std::mem::zeroed());
        if GetWindowRect(hwnd as _, &mut w) == 0 || GetClientRect(hwnd as _, &mut c) == 0 {
            return None;
        }
        let extra = ((w.right - w.left) - (c.right - c.left), (w.bottom - w.top) - (c.bottom - c.top));
        Some(((w.left, w.top, w.right, w.bottom), extra))
    }
}

/// Curseur de redimensionnement pour un bord ou un coin.
fn resize_icon(dir: (i8, i8)) -> Option<CursorIcon> {
    match dir {
        (0, 0) => None,
        (0, _) => Some(CursorIcon::ResizeVertical),
        (_, 0) => Some(CursorIcon::ResizeHorizontal),
        (a, b) if a == b => Some(CursorIcon::ResizeNwSe),
        _ => Some(CursorIcon::ResizeNeSw),
    }
}

impl Pin {
    /// Taille limitée entre 10 % et 400 % de la taille réelle (et pas trop petite pour être saisie).
    fn clamp(&self, s: f32, ppp: f32) -> f32 {
        let lo = (0.1 / ppp).max(32.0 / self.size.x.max(self.size.y));
        s.clamp(lo, (4.0 / ppp).max(lo))
    }

    /// Nouvelle taille, coin haut-gauche fixe (clavier).
    fn set_scale(&mut self, ctx: &egui::Context, s: f32, now: f64) {
        let s = self.clamp(s, ctx.pixels_per_point());
        if (s - self.scale).abs() > 1e-4 {
            self.scale = s;
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(self.size * s));
        }
        self.show(Badge::Size, now);
    }

    /// Nouvelle taille autour d'un point de l'écran (la souris) : ce qui est sous la souris y reste
    /// (molette, double-clic).
    fn scale_around(&mut self, ctx: &egui::Context, s: f32, now: f64, (ax, ay): (i32, i32)) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER};
        let ppp = ctx.pixels_per_point();
        let Some(((l, t, r, b), extra)) = window_rect(self.hwnd) else {
            return self.set_scale(ctx, s, now);
        };
        let s = self.clamp(s, ppp);
        self.show(Badge::Size, now);
        if (s - self.scale).abs() < 1e-4 {
            return;
        }
        self.scale = s;
        let (w0, h0) = ((r - l - extra.0).max(1) as f32, (b - t - extra.1).max(1) as f32);
        let fx = ((ax - l) as f32 / w0).clamp(0.0, 1.0);
        let fy = ((ay - t) as f32 / h0).clamp(0.0, 1.0);
        let (w, h) = ((self.size.x * s * ppp).round() as i32, (self.size.y * s * ppp).round() as i32);
        let x = ax - (fx * w as f32).round() as i32;
        let y = ay - (fy * h as f32).round() as i32;
        unsafe { SetWindowPos(self.hwnd as _, std::ptr::null_mut(), x, y, w + extra.0, h + extra.1, SWP_NOZORDER | SWP_NOACTIVATE) };
    }

    /// Opacité de toute la fenêtre (de 20 % à 100 %).
    fn set_opacity(&mut self, o: f32, now: f64) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetLayeredWindowAttributes, SetWindowLongPtrW, GWL_EXSTYLE, LWA_ALPHA, WS_EX_LAYERED,
        };
        self.opacity = o.clamp(0.2, 1.0);
        self.show(Badge::Opacity, now);
        if self.hwnd == 0 {
            return;
        }
        unsafe {
            if !self.layered {
                let ex = GetWindowLongPtrW(self.hwnd as _, GWL_EXSTYLE);
                SetWindowLongPtrW(self.hwnd as _, GWL_EXSTYLE, ex | WS_EX_LAYERED as isize);
                self.layered = true;
            }
            SetLayeredWindowAttributes(self.hwnd as _, 0, (self.opacity * 255.0).round() as u8, LWA_ALPHA);
        }
    }

    fn show(&mut self, b: Badge, now: f64) {
        self.badge = b;
        self.badge_at = now;
    }

    /// Taille en % de la taille réelle de la capture.
    fn percent(&self, ppp: f32) -> f32 {
        (self.scale * ppp * 100.0).round()
    }

    /// Suit la souris pendant un redimensionnement par un bord ou un coin : l'image garde ses
    /// proportions et le bord opposé ne bouge pas.
    fn drag_resize(&mut self, ppp: f32, now: f64) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER};
        let Some(r) = &self.resize else { return };
        let (cx, cy) = cursor();
        let (l, t, rr, b) = r.rect;
        let (w0, h0) = ((rr - l - r.extra.0) as f32, (b - t - r.extra.1) as f32);
        let kx = (w0 + r.dir.0 as f32 * (cx - r.cursor.0) as f32) / w0.max(1.0);
        let ky = (h0 + r.dir.1 as f32 * (cy - r.cursor.1) as f32) / h0.max(1.0);
        let k = match r.dir {
            (0, _) => ky,
            (_, 0) => kx,
            _ if (kx - 1.0).abs() > (ky - 1.0).abs() => kx,
            _ => ky,
        };
        let (start, dir, extra) = (r.scale, r.dir, r.extra);
        let s = self.clamp(start * k, ppp);
        if (s - self.scale).abs() < 1e-4 {
            return;
        }
        self.scale = s;
        self.show(Badge::Size, now);
        let w = (self.size.x * s * ppp).round() as i32 + extra.0;
        let h = (self.size.y * s * ppp).round() as i32 + extra.1;
        let x = if dir.0 < 0 { rr - w } else { l };
        let y = if dir.1 < 0 { b - h } else { t };
        // position et taille d'un seul coup : pas de tremblement quand on tire le bord gauche ou haut
        unsafe { SetWindowPos(self.hwnd as _, std::ptr::null_mut(), x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE) };
    }
}

impl eframe::App for Pin {
    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        // capture épinglée : elle ne fait qu'afficher une image, donc mode efficacité (feuille verte) ;
        // pleine vitesse le temps qu'on la déplace ou la redimensionne
        let foc = ctx.input(|i| i.focused);
        if self.eco != Some(!foc) {
            self.eco = Some(!foc);
            crate::common::set_background_mode(!foc);
        }
        let ppp = ctx.pixels_per_point();
        let (now, pressed, down, at, hover, scroll, esc, rclick) = ctx.input(|i| {
            (
                i.time,
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.interact_pos(),
                i.pointer.hover_pos(),
                i.smooth_scroll_delta.y,
                i.key_pressed(Key::Escape),
                i.pointer.secondary_clicked(),
            )
        });
        let (bigger, smaller, real, back) = ctx.input(|i| {
            (
                i.key_pressed(Key::Plus) || i.key_pressed(Key::Equals),
                i.key_pressed(Key::Minus),
                i.key_pressed(Key::Num1),
                i.key_pressed(Key::Num0),
            )
        });
        // Ctrl + molette : egui la transforme en zoom (facteur) ; Ctrl+C : événement Copy
        let (fade, copy) = ctx.input(|i| {
            (
                i.zoom_delta(),
                i.events.iter().any(|e| matches!(e, egui::Event::Copy)) || (i.modifiers.command && i.key_pressed(Key::C)),
            )
        });
        if esc || rclick {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        let area = ctx.screen_rect().size();
        let edge = 10.0_f32.min(area.x.min(area.y) / 4.0);
        let dir_at = |p: Pos2| -> (i8, i8) {
            let dx = if p.x < edge { -1 } else if p.x > area.x - edge { 1 } else { 0 };
            let dy = if p.y < edge { -1 } else if p.y > area.y - edge { 1 } else { 0 };
            (dx, dy)
        };

        if let Some(r) = &self.resize {
            if let Some(c) = resize_icon(r.dir) {
                ctx.set_cursor_icon(c);
            }
            if down {
                self.drag_resize(ppp, now);
                ctx.request_repaint();
            } else {
                self.resize = None;
            }
        } else if pressed {
            let dir = at.map(dir_at).unwrap_or((0, 0));
            match window_rect(self.hwnd) {
                Some((rect, extra)) if dir != (0, 0) => {
                    self.resize = Some(Resize { cursor: cursor(), rect, extra, scale: self.scale, dir });
                }
                _ if now - self.last_press < 0.4 => {
                    // double-clic : taille réelle, ou retour à la taille de départ si on y est déjà
                    self.last_press = -1.0;
                    let s = if self.percent(ppp) == 100.0 { self.start } else { 1.0 / ppp };
                    self.scale_around(ctx, s, now, cursor());
                }
                _ => {
                    self.last_press = now;
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
            }
        } else if let Some(c) = hover.map(dir_at).and_then(resize_icon) {
            ctx.set_cursor_icon(c);
        }

        if scroll != 0.0 && self.resize.is_none() {
            self.scale_around(ctx, self.scale * (1.0 + scroll * 0.002), now, cursor());
        }
        if (fade - 1.0).abs() > 1e-4 && self.resize.is_none() {
            self.set_opacity(self.opacity + fade.ln() * 0.5, now); // un cran de molette ≈ 10 %
        }
        if copy {
            let p = std::path::PathBuf::from(&self.path);
            if crate::common::is_gif(&p) {
                crate::common::copy_files(&[p]); // en fichier : il reste animé une fois collé
                self.show(Badge::Copied, now);
            } else if let Ok(img) = image::open(&p) {
                crate::common::copy_to_clipboard(&img.to_rgba8());
                self.show(Badge::Copied, now);
            }
        }
        if let Some(a) = self.anim.as_mut() {
            a.tick(&mut self.tex, ctx, Default::default());
        }
        if bigger || smaller {
            let p = self.percent(ppp);
            let next = if bigger { STEPS.iter().find(|&&s| s > p + 0.5) } else { STEPS.iter().rev().find(|&&s| s < p - 0.5) };
            if let Some(&n) = next {
                self.set_scale(ctx, n / 100.0 / ppp, now);
            }
        }
        if real {
            self.set_scale(ctx, 1.0 / ppp, now);
        }
        if back {
            self.set_scale(ctx, self.start, now);
        }

        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
            let r = ctx.screen_rect();
            let p = ui.painter();
            p.image(self.tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            p.rect_stroke(r, 0.0, Stroke::new(1.0_f32, Color32::from_black_alpha(160)));
            // poignée dans le coin bas-droit au survol : on voit qu'on peut tirer les bords
            if hover.is_some() || self.resize.is_some() {
                let c = r.max - vec2(3.0, 3.0);
                for k in [4.0, 8.0, 12.0] {
                    let (a, b) = (c - vec2(k, 0.0), c - vec2(0.0, k));
                    p.line_segment([a + vec2(1.0, 1.0), b + vec2(1.0, 1.0)], Stroke::new(1.5_f32, Color32::from_black_alpha(150)));
                    p.line_segment([a, b], Stroke::new(1.5_f32, Color32::from_white_alpha(220)));
                }
            }
            // taille, opacité ou « Copiée » un court instant après chaque changement
            let age = (now - self.badge_at) as f32;
            if age < 1.2 {
                let alpha = ((1.2 - age) / 0.3).clamp(0.0, 1.0);
                let font = FontId::proportional(13.0);
                let txt = match self.badge {
                    Badge::Size => format!("{} %", self.percent(ppp)),
                    Badge::Opacity => format!("{} {} %", crate::i18n::tr("Opacité"), (self.opacity * 100.0).round()),
                    Badge::Copied => crate::i18n::tr("Copiée").to_string(),
                };
                let g = ctx.fonts(|f| f.layout_no_wrap(txt.clone(), font.clone(), Color32::WHITE));
                let pill = Rect::from_center_size(r.center(), g.size() + vec2(16.0, 8.0));
                p.rect_filled(pill, 6.0, Color32::from_black_alpha((180.0 * alpha) as u8));
                p.text(r.center(), Align2::CENTER_CENTER, txt, font, Color32::from_white_alpha((255.0 * alpha) as u8));
                ctx.request_repaint();
            }
        });
    }
}

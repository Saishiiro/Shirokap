//! Enregistrement d'une zone de l'écran en GIF animé. La zone est choisie comme une capture de zone
//! (« Zone → GIF »), puis une petite barre apparaît à côté : durée, Arrêter, Annuler. Un cadre rouge
//! entoure la zone ; ni la barre ni le cadre n'apparaissent dans le GIF. Le même raccourci (ou l'entrée
//! du tray) arrête l'enregistrement. Le GIF est enregistré comme une capture : dossier, nom, miniature,
//! presse-papiers (en fichier, pour qu'il reste animé), bip et aperçu selon les réglages.
//!
//! Deux fils : l'un prend les images de la zone à intervalle régulier, l'autre les écrit dans le GIF au
//! fur et à mesure. Seule la partie qui a changé depuis l'image précédente est écrite (les pixels
//! identiques y sont transparents) : un GIF d'interface reste petit. Si l'écriture prend du retard,
//! des images sont sautées mais la durée reste juste (chaque image garde son heure de prise).
use crate::common::*;
use crate::gallery::ui_kit::{apply_style, install_fonts, palette, Pal};
use crate::i18n::*;
use crate::icons;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke};
use std::{
    fs,
    io::BufWriter,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering},
        mpsc::{self, Receiver, SyncSender},
        Arc,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// Durée maximale : au-delà, l'enregistrement s'arrête et le GIF est enregistré.
const MAX_SECS: f64 = 60.0;
/// Taille de la barre, en points.
const BAR_W: f32 = 320.0;
const BAR_H: f32 = 46.0;
/// Verrou « un enregistrement est en cours » (le raccourci l'arrête alors au lieu d'en lancer un).
const LOCK: &str = "Local\\ShirokapGif";

// état, partagé entre la barre et le fil d'écriture
const RECORDING: u8 = 0;
const DONE: u8 = 1;
const FAILED: u8 = 2;
const CANCELLED: u8 = 3;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Un enregistrement GIF est-il en cours ?
pub fn recording() -> bool {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, GetLastError},
        System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE},
    };
    unsafe {
        let h = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, wide(LOCK).as_ptr());
        if !h.is_null() {
            CloseHandle(h);
            return true;
        }
        GetLastError() == 5 // ERROR_ACCESS_DENIED : il existe (enregistrement lancé en administrateur)
    }
}

/// Demande à l'enregistrement en cours de s'arrêter et d'enregistrer le GIF.
pub fn request_stop() {
    let _ = fs::write(gif_cmd_path(), "stop");
}

/// Ce que le fil de prise d'images envoie au fil d'écriture.
enum Msg {
    /// une image RGBA de la zone, et son heure de prise (secondes depuis le début)
    Frame(f64, Vec<u8>),
    /// fin de l'enregistrement, à cette heure-là
    End(f64),
}

/// `rect` : « x,y,l,h » en pixels d'écran ; `title` et `app` : pour le nom du fichier.
pub fn run(rect: String, title: String, app: String) {
    let v: Vec<i32> = rect.split(',').filter_map(|s| s.trim().parse().ok()).collect();
    let [x, y, w, h] = v[..] else { return };
    if w < 2 || h < 2 {
        return;
    }
    // un seul enregistrement à la fois
    let _lock = unsafe {
        use windows_sys::Win32::{Foundation::GetLastError, System::Threading::CreateMutexW};
        let m = CreateMutexW(std::ptr::null(), 0, wide(LOCK).as_ptr());
        if m.is_null() || GetLastError() == 183 {
            return;
        }
        m
    };
    let _ = fs::remove_file(gif_cmd_path()); // pas de vieille demande oubliée
    let cfg = Config::load();
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([BAR_W, BAR_H])
            .with_position(pos2(-32000.0, -32000.0)) // placée ensuite près de la zone, en vrais pixels
            .with_decorations(false)
            .with_resizable(false)
            .with_always_on_top()
            .with_active(false)
            .with_taskbar(false)
            .with_title("Shirokap GIF"),
        ..Default::default()
    };
    let _ = eframe::run_native(
        "Shirokap GIF",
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
            Ok(Box::new(Bar {
                hwnd,
                zone: (x, y, w, h),
                placed: 0,
                opened: Instant::now(),
                borders: Vec::new(),
                t0: None,
                elapsed: 0.0,
                stopping: false,
                countdown: if cfg.gif_countdown { 3.0 } else { 0.0 },
                stop: Arc::new(AtomicBool::new(false)),
                paused: Arc::new(AtomicBool::new(false)),
                rec_ms: Arc::new(AtomicU64::new(0)),
                cancel: Arc::new(AtomicBool::new(false)),
                phase: Arc::new(AtomicU8::new(RECORDING)),
                threads: Vec::new(),
                check: Instant::now(),
                failed_at: None,
                pal: palette(&cfg.theme),
                cfg,
                title,
                app,
            }))
        }),
    );
}

struct Bar {
    hwnd: isize,
    zone: (i32, i32, i32, i32), // x, y, largeur, hauteur (pixels d'écran)
    placed: u8,
    opened: Instant,
    borders: Vec<isize>,
    t0: Option<Instant>, // début de la prise d'images
    elapsed: f64,        // durée enregistrée (sans les pauses)
    stopping: bool,
    countdown: f64, // compte à rebours avant le début (secondes, 0 = aucun)
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    rec_ms: Arc<AtomicU64>, // durée enregistrée, tenue à jour par le fil de prise d'images
    cancel: Arc<AtomicBool>,
    phase: Arc<AtomicU8>,
    threads: Vec<JoinHandle<()>>,
    check: Instant,
    failed_at: Option<Instant>,
    pal: Pal,
    cfg: Config,
    title: String,
    app: String,
}

impl Bar {
    /// Lance les deux fils (prise d'images et écriture du GIF).
    fn start(&mut self) {
        let t0 = Instant::now();
        self.t0 = Some(t0);
        // quelques images d'avance pour le fil d'écriture, sans dépasser ~150 Mo (zone en 4K : 4 images)
        let frame_bytes = (self.zone.2 as usize * self.zone.3 as usize * 4).max(1);
        let (tx, rx) = mpsc::sync_channel::<Msg>((150_000_000 / frame_bytes).clamp(2, 12));
        let (zone, fps, cursor, stop) = (self.zone, self.cfg.gif_fps.clamp(5, 30), self.cfg.gif_cursor, self.stop.clone());
        let (paused, rec_ms, words) = (self.paused.clone(), self.rec_ms.clone(), self.cfg.blocklist.clone());
        self.threads.push(std::thread::spawn(move || grab(zone, fps, cursor, &words, Clock { stop, paused, rec_ms }, tx, t0)));
        let (cancel, phase, cfg, title, app) = (self.cancel.clone(), self.phase.clone(), self.cfg.clone(), self.title.clone(), self.app.clone());
        let (w, h) = (zone.2 as u32, zone.3 as u32);
        self.threads.push(std::thread::spawn(move || {
            let tmp = std::env::temp_dir().join(format!("shirokap-gif-{}.gif", std::process::id()));
            let r = write_gif(rx, w, h, &tmp, &cancel);
            let state = match r {
                Ok(first) => match save(&cfg, &tmp, first, w, h, &title, &app) {
                    Some(_) => DONE,
                    None => FAILED,
                },
                Err(e) if e == "cancelled" => CANCELLED,
                Err(e) => {
                    log(&format!("GIF recording failed: {e}"));
                    FAILED
                }
            };
            let _ = fs::remove_file(&tmp);
            phase.store(state, Ordering::Release);
        }));
    }

    fn finish(&mut self, cancel: bool) {
        if cancel {
            self.cancel.store(true, Ordering::Release);
        }
        self.stop.store(true, Ordering::Release);
        self.stopping = true;
        if self.t0.is_none() {
            // arrêté avant d'avoir commencé : rien à enregistrer
            self.phase.store(CANCELLED, Ordering::Release);
        }
        hide_borders(&self.borders);
    }
}

impl eframe::App for Bar {
    fn clear_color(&self, _v: &egui::Visuals) -> [f32; 4] {
        self.pal.bg.to_normalized_gamma_f32()
    }

    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        // placement près de la zone, en vrais pixels (sur les premières images : la taille réelle n'est
        // connue qu'avec l'échelle de l'écran), puis le cadre autour de la zone
        if self.placed < 3 {
            self.placed += 1;
            let ppp = ctx.pixels_per_point();
            place_bar(self.hwnd, self.zone, BAR_W * ppp, BAR_H * ppp);
            if self.borders.is_empty() {
                self.borders = show_borders(self.zone);
            }
        }
        // la prise d'images commence un instant après (le temps que la sélection de zone disparaisse),
        // ou après le compte à rebours
        let wait = 0.3 + self.countdown;
        if self.t0.is_none() && !self.stopping && self.placed >= 3 && self.opened.elapsed().as_secs_f64() >= wait {
            self.start();
        }
        // fermeture demandée (Alt+F4, fin de session…) : on enregistre ce qui a été pris
        if ctx.input(|i| i.viewport().close_requested()) && self.phase.load(Ordering::Acquire) == RECORDING {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if !self.stopping {
                self.finish(false);
            }
        }
        // demande du raccourci ou du tray
        if self.check.elapsed() >= Duration::from_millis(200) {
            self.check = Instant::now();
            if let Ok(c) = fs::read_to_string(gif_cmd_path()) {
                let _ = fs::remove_file(gif_cmd_path());
                if !self.stopping {
                    self.finish(c.trim() == "cancel");
                }
            }
        }
        if self.t0.is_some() && !self.stopping {
            self.elapsed = self.rec_ms.load(Ordering::Acquire) as f64 / 1000.0;
            if self.elapsed >= MAX_SECS - 0.05 {
                self.finish(false); // durée maximale : le fil de prise s'est arrêté de lui-même
            }
        }
        match self.phase.load(Ordering::Acquire) {
            DONE | CANCELLED => {
                for t in self.threads.drain(..) {
                    let _ = t.join();
                }
                close_borders(&mut self.borders);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            FAILED => {
                self.stop.store(true, Ordering::Release); // la prise d'images s'arrête aussi
                hide_borders(&self.borders);
                let t = *self.failed_at.get_or_insert_with(Instant::now);
                if t.elapsed() >= Duration::from_secs(4) {
                    close_borders(&mut self.borders);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
            }
            _ => {}
        }
        ctx.request_repaint_after(Duration::from_millis(100));

        let pal = self.pal;
        let phase = self.phase.load(Ordering::Acquire);
        egui::CentralPanel::default().frame(egui::Frame::none().fill(pal.bg)).show(ctx, |ui| {
            let full = ui.max_rect();
            let p = ui.painter().clone();
            p.rect_stroke(full.shrink(0.5), 8.0, Stroke::new(1.0_f32, pal.line));
            let red = if pal.dark { Color32::from_rgb(248, 113, 113) } else { Color32::from_rgb(220, 38, 38) };
            // le point rouge se voit mal sur certains fonds (thème Shirokap) : un anneau du texte l'entoure
            let ring = crate::gallery::ui_kit::contrast(red, pal.bg) < 3.0;
            if phase == FAILED {
                p.text(full.center(), Align2::CENTER_CENTER, tr("Échec de l'enregistrement du GIF (voir le journal)"), FontId::proportional(13.0), pal.text);
                return;
            }
            if self.stopping {
                p.text(full.center(), Align2::CENTER_CENTER, tr("Enregistrement du GIF…"), FontId::proportional(14.0), pal.text);
                return;
            }
            let paused = self.paused.load(Ordering::Acquire);
            let amber = crate::gallery::ui_kit::warn_col(pal.dark);
            if ring {
                p.circle_stroke(full.left_center() + vec2(20.0, 0.0), 7.5, Stroke::new(1.5_f32, pal.text.gamma_multiply(0.8)));
            }
            let dot = full.left_center() + vec2(20.0, 0.0);
            let waiting = self.t0.is_none();
            if waiting && self.countdown > 0.0 {
                // compte à rebours : 3, 2, 1
                let left = (0.3 + self.countdown - self.opened.elapsed().as_secs_f64()).ceil().max(1.0) as u32;
                p.circle_filled(dot, 6.0, amber);
                p.text(dot + vec2(14.0, 0.0), Align2::LEFT_CENTER, trf("Début dans {0}…", &[&left]), FontId::proportional(14.0), pal.text);
            } else {
                // point rouge qui clignote doucement (fixe et orange en pause), puis la durée
                let blink = (ctx.input(|i| i.time) * 2.0).sin() as f32 * 0.5 + 0.5;
                if paused {
                    p.circle_filled(dot, 6.0, amber);
                } else {
                    p.circle_filled(dot, 6.0, red.gamma_multiply(0.55 + 0.45 * blink));
                }
                let secs = self.elapsed as u64;
                p.text(dot + vec2(14.0, 0.0), Align2::LEFT_CENTER, format!("{}:{:02}", secs / 60, secs % 60), FontId::monospace(15.0), pal.text);
                let tag = if paused { tr("En pause") } else { "GIF" };
                p.text(dot + vec2(62.0, 0.0), Align2::LEFT_CENTER, tag, FontId::proportional(12.0), if paused { pal.text } else { pal.text.gamma_multiply(0.8) });
            }
            // Pause / Reprendre, Arrêter (enregistre le GIF) et Annuler
            let x = Rect::from_center_size(full.right_center() - vec2(24.0, 0.0), vec2(30.0, 30.0));
            let stop = Rect::from_min_max(pos2(x.min.x - 8.0 - 104.0, full.min.y + 7.0), pos2(x.min.x - 8.0, full.max.y - 7.0));
            let rs = ui.interact(stop, ui.id().with("stop"), Sense::click());
            let hov = ui.ctx().animate_bool_with_time(rs.id.with("h"), rs.hovered(), crate::motion::t(0.12));
            // bouton rouge plein, texte blanc : lisible sur tous les thèmes (contraste 4,8, 6,4 au survol)
            let fill = Color32::from_rgb(220, 38, 38).lerp_to_gamma(Color32::from_rgb(185, 28, 28), hov);
            p.rect_filled(stop, 8.0, fill);
            p.text(stop.left_center() + vec2(18.0, 0.0), Align2::CENTER_CENTER, icons::STOP, FontId::proportional(15.0), Color32::WHITE);
            p.text(stop.left_center() + vec2(32.0, 0.0), Align2::LEFT_CENTER, tr("Arrêter"), FontId::proportional(13.5), Color32::WHITE);
            let rx = ui.interact(x, ui.id().with("cancel"), Sense::click());
            let hx = ui.ctx().animate_bool_with_time(rx.id.with("h"), rx.hovered(), crate::motion::t(0.12));
            p.rect_filled(x, 8.0, pal.button.lerp_to_gamma(pal.hover, hx));
            p.text(x.center(), Align2::CENTER_CENTER, icons::CLOSE, FontId::proportional(14.0), pal.text);
            if rs.hovered() || rx.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let rx = rx.on_hover_text(tr("Annuler"));
            let pz = Rect::from_center_size(pos2(stop.min.x - 8.0 - 15.0, full.center().y), vec2(30.0, 30.0));
            let mut toggle = false;
            if !waiting {
                let rp = ui.interact(pz, ui.id().with("pause"), Sense::click());
                let hp = ui.ctx().animate_bool_with_time(rp.id.with("h"), rp.hovered(), crate::motion::t(0.12));
                p.rect_filled(pz, 8.0, pal.button.lerp_to_gamma(pal.hover, hp));
                p.text(pz.center(), Align2::CENTER_CENTER, if paused { icons::PLAY } else { icons::PAUSE }, FontId::proportional(14.0), pal.text);
                if rp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                toggle = rp.on_hover_text(if paused { tr("Reprendre") } else { tr("Pause") }).clicked();
            }
            if rs.clicked() {
                self.finish(false);
            } else if rx.clicked() {
                self.finish(true);
            } else if toggle {
                self.paused.store(!paused, Ordering::Release);
            }
        });
    }
}

// ---------- prise des images ----------

/// Commandes et horloge partagées avec la barre.
struct Clock {
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    rec_ms: Arc<AtomicU64>, // durée enregistrée, publiée pour la barre
}

/// Prend la zone à intervalle régulier (GDI : rapide pour une partie de l'écran), avec la souris si
/// demandé, et l'envoie au fil d'écriture. S'il est en retard, l'image est sautée. Les pauses ne
/// comptent pas : l'heure de chaque image est la durée enregistrée, sans elles.
fn grab((x, y, w, h): (i32, i32, i32, i32), fps: u32, cursor: bool, words: &str, clock: Clock, tx: SyncSender<Msg>, t0: Instant) {
    use windows_sys::Win32::{
        Graphics::Gdi::*,
        Media::{timeBeginPeriod, timeEndPeriod},
        UI::WindowsAndMessaging::{DrawIconEx, GetCursorInfo, GetIconInfo, CURSORINFO, CURSOR_SHOWING, DI_NORMAL, ICONINFO},
    };
    let interval = 1.0 / fps as f64;
    unsafe {
        timeBeginPeriod(1); // des pauses précises au milliseconde près
        let screen = GetDC(std::ptr::null_mut());
        let mem = CreateCompatibleDC(screen);
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w;
        bmi.bmiHeader.biHeight = -h; // de haut en bas
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let dib = CreateDIBSection(mem, &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if dib.is_null() || bits.is_null() {
            log("GIF recording: could not create the capture bitmap");
            DeleteDC(mem);
            ReleaseDC(std::ptr::null_mut(), screen);
            timeEndPeriod(1);
            let _ = tx.send(Msg::End(0.0));
            return;
        }
        let old = SelectObject(mem, dib);
        let len = (w * h * 4) as usize;
        let mut n: u64 = 0;
        let mut paused_total = Duration::ZERO;
        let mut pause_from: Option<Instant> = None;
        let mut watched = crate::watched::Watched::default();
        loop {
            let rec = |pt: Duration| t0.elapsed().saturating_sub(pt).as_secs_f64();
            if clock.paused.load(Ordering::Acquire) && !clock.stop.load(Ordering::Acquire) {
                pause_from.get_or_insert_with(Instant::now);
                std::thread::sleep(Duration::from_millis(15));
                continue;
            }
            if let Some(p) = pause_from.take() {
                paused_total += p.elapsed();
            }
            let due = t0 + paused_total + Duration::from_secs_f64(n as f64 * interval);
            let now = Instant::now();
            if due > now {
                std::thread::sleep(due - now);
            }
            if clock.paused.load(Ordering::Acquire) && !clock.stop.load(Ordering::Acquire) {
                continue; // mis en pause pendant l'attente
            }
            let t = rec(paused_total);
            if clock.stop.load(Ordering::Acquire) || t >= MAX_SECS {
                let t = t.min(MAX_SECS);
                clock.rec_ms.store((t * 1000.0) as u64, Ordering::Release);
                let _ = tx.send(Msg::End(t));
                break;
            }
            let hidden = watched.active(words);
            BitBlt(mem, 0, 0, w, h, screen, x, y, SRCCOPY | CAPTUREBLT);
            if cursor {
                let mut ci: CURSORINFO = std::mem::zeroed();
                ci.cbSize = size_of::<CURSORINFO>() as u32;
                if GetCursorInfo(&mut ci) != 0 && ci.flags & CURSOR_SHOWING != 0 && !ci.hCursor.is_null() {
                    let mut ii: ICONINFO = std::mem::zeroed();
                    if GetIconInfo(ci.hCursor, &mut ii) != 0 {
                        let cx = ci.ptScreenPos.x - ii.xHotspot as i32 - x;
                        let cy = ci.ptScreenPos.y - ii.yHotspot as i32 - y;
                        DrawIconEx(mem, cx, cy, ci.hCursor, 0, 0, 0, std::ptr::null_mut(), DI_NORMAL);
                        if !ii.hbmMask.is_null() {
                            DeleteObject(ii.hbmMask);
                        }
                        if !ii.hbmColor.is_null() {
                            DeleteObject(ii.hbmColor);
                        }
                    }
                }
            }
            GdiFlush();
            // BGRA → RGBA, opaque
            let src = std::slice::from_raw_parts(bits as *const u8, len);
            let mut px = vec![0u8; len];
            for (d, s) in px.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
                d[0] = s[2];
                d[1] = s[1];
                d[2] = s[0];
                d[3] = 255;
            }
            // une fenêtre à ne jamais capturer (avant ou juste après l'image) : le GIF reste sur la précédente
            if !hidden && !watched.active(words) {
                let _ = tx.try_send(Msg::Frame(t, px)); // plein : image sautée
            }
            clock.rec_ms.store((t * 1000.0) as u64, Ordering::Release);
            // en retard (zone très grande, machine chargée) : on reprend au prochain créneau
            n = (n + 1).max((rec(paused_total) / interval) as u64 + 1);
        }
        SelectObject(mem, old);
        DeleteObject(dib);
        DeleteDC(mem);
        ReleaseDC(std::ptr::null_mut(), screen);
        timeEndPeriod(1);
    }
}

// ---------- écriture du GIF ----------

/// Rectangle des pixels qui diffèrent entre deux images (x0, y0, x1, y1 exclus), ou None si identiques.
fn changed(a: &[u8], b: &[u8], w: usize, h: usize) -> Option<(usize, usize, usize, usize)> {
    let row = w * 4;
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        let (ra, rb) = (&a[y * row..(y + 1) * row], &b[y * row..(y + 1) * row]);
        if ra == rb {
            continue;
        }
        let first = ra.chunks_exact(4).zip(rb.chunks_exact(4)).position(|(p, q)| p != q).unwrap_or(0);
        let last = w - 1 - ra.chunks_exact(4).rev().zip(rb.chunks_exact(4).rev()).position(|(p, q)| p != q).unwrap_or(0);
        x0 = x0.min(first);
        x1 = x1.max(last + 1);
        y0 = y0.min(y);
        y1 = y + 1;
    }
    (x1 > x0 && y1 > y0).then_some((x0, y0, x1, y1))
}

/// En centièmes de seconde (l'unité des GIF), arrondi sur le temps total : pas de dérive.
fn cs(t: f64) -> i64 {
    (t * 100.0).round() as i64
}

/// Écrit un GIF image par image : seule la partie qui a changé depuis l'image précédente est écrite,
/// ses pixels identiques étant transparents. Une image n'est écrite qu'une fois connue l'heure de la
/// suivante (sa durée) ; des images identiques à la précédente ne font qu'allonger sa durée.
pub struct GifWriter<W: std::io::Write = BufWriter<fs::File>> {
    enc: gif::Encoder<W>,
    w: usize,
    h: usize,
    prev: Option<Vec<u8>>,
    pending: Option<(f64, gif::Frame<'static>)>,
}

impl GifWriter {
    pub fn new(path: &std::path::Path, w: u32, h: u32) -> Result<Self, String> {
        let file = fs::File::create(path).map_err(|e| e.to_string())?;
        GifWriter::to(BufWriter::new(file), w, h)
    }
}

impl<W: std::io::Write> GifWriter<W> {
    /// Écrit dans `out` (un fichier, ou un simple compteur d'octets pour estimer le poids).
    pub fn to(out: W, w: u32, h: u32) -> Result<Self, String> {
        let mut enc = gif::Encoder::new(out, w as u16, h as u16, &[]).map_err(|e| e.to_string())?;
        enc.set_repeat(gif::Repeat::Infinite).map_err(|e| e.to_string())?;
        Ok(Self { enc, w: w as usize, h: h as usize, prev: None, pending: None })
    }

    fn flush_pending(&mut self, until: f64) -> Result<(), String> {
        if let Some((t, mut f)) = self.pending.take() {
            f.delay = (cs(until) - cs(t)).clamp(2, u16::MAX as i64) as u16;
            self.enc.write_frame(&f).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Ajoute une image RGBA opaque de la taille du GIF, affichée à partir de `t` secondes.
    pub fn push(&mut self, t: f64, px: Vec<u8>) -> Result<(), String> {
        use gif::{DisposalMethod, Frame};
        let (w, h) = (self.w, self.h);
        let mut frame = match &self.prev {
            None => {
                let mut buf = px.clone();
                Frame::from_rgba_speed(w as u16, h as u16, &mut buf, 10)
            }
            Some(old) => {
                let Some((x0, y0, x1, y1)) = changed(old, &px, w, h) else { return Ok(()) }; // rien n'a bougé
                let (bw, bh) = (x1 - x0, y1 - y0);
                let mut buf = Vec::with_capacity(bw * bh * 4);
                for y in y0..y1 {
                    let i = (y * w + x0) * 4;
                    for (o, n) in old[i..i + bw * 4].chunks_exact(4).zip(px[i..i + bw * 4].chunks_exact(4)) {
                        buf.extend_from_slice(if o == n { &[0, 0, 0, 0] } else { n });
                    }
                }
                let mut f = Frame::from_rgba_speed(bw as u16, bh as u16, &mut buf, 10);
                f.left = x0 as u16;
                f.top = y0 as u16;
                f
            }
        };
        frame.dispose = DisposalMethod::Keep;
        self.flush_pending(t)?;
        self.pending = Some((t, frame));
        self.prev = Some(px);
        Ok(())
    }

    /// Termine le GIF : la dernière image dure jusqu'à `end` secondes. Renvoie la sortie.
    pub fn finish(mut self, end: f64) -> Result<W, String> {
        let last = self.pending.as_ref().map(|p| p.0).unwrap_or(0.0);
        self.flush_pending(end.max(last + 0.02))?;
        let mut out = self.enc.into_inner().map_err(|e| e.to_string())?;
        out.flush().map_err(|e| e.to_string())?;
        Ok(out)
    }
}

/// Écrit le GIF dans `tmp` au fil des images reçues. Renvoie la première image (pour la miniature).
fn write_gif(rx: Receiver<Msg>, w: u32, h: u32, tmp: &std::path::Path, cancel: &AtomicBool) -> Result<image::RgbaImage, String> {
    let mut out = GifWriter::new(tmp, w, h)?;
    let mut first: Option<Vec<u8>> = None;
    let (mut last, mut end) = (0.0, None);
    for msg in rx.iter() {
        if cancel.load(Ordering::Acquire) {
            return Err("cancelled".into());
        }
        match msg {
            Msg::Frame(t, px) => {
                if first.is_none() {
                    first = Some(px.clone());
                }
                last = t;
                out.push(t, px)?;
            }
            Msg::End(t) => {
                end = Some(t);
                break;
            }
        }
    }
    if cancel.load(Ordering::Acquire) {
        return Err("cancelled".into());
    }
    let first = first.ok_or("no frame")?;
    out.finish(end.unwrap_or(last + 0.1))?;
    image::RgbaImage::from_raw(w, h, first).ok_or_else(|| "bad frame".to_string())
}

/// Range le GIF terminé comme une capture : dossier et nom, miniature, presse-papiers, bip, aperçu.
fn save(cfg: &Config, tmp: &PathBuf, first: image::RgbaImage, w: u32, h: u32, title: &str, app: &str) -> Option<PathBuf> {
    let path = capture_path(cfg, title, app, "gif", (w, h))?;
    make_thumb(&first, &thumb_path(&path));
    // déplacé ; s'il est sur un autre disque que le dossier temporaire, copié
    if fs::rename(tmp, &path).is_err() && fs::copy(tmp, &path).is_err() {
        log(&format!("failed to write file: {}", path.display()));
        let _ = fs::remove_file(thumb_path(&path));
        return None;
    }
    if cfg.clipboard {
        copy_files(std::slice::from_ref(&path));
    }
    if cfg.sound {
        beep();
    }
    show_preview(cfg, &path);
    Some(path)
}

// ---------- barre et cadre ----------

/// Place la barre sous la zone (ou au-dessus, ou dedans en bas s'il n'y a pas la place), devant les
/// autres fenêtres, sans l'activer ; coins arrondis et absente des captures.
fn place_bar(hwnd: isize, (zx, zy, zw, zh): (i32, i32, i32, i32), w: f32, h: f32) {
    use windows_sys::Win32::{
        Foundation::RECT,
        Graphics::{
            Dwm::DwmSetWindowAttribute,
            Gdi::{GetMonitorInfoW, MonitorFromRect, MONITORINFO, MONITOR_DEFAULTTONEAREST},
        },
        UI::WindowsAndMessaging::{SetWindowDisplayAffinity, SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW, WDA_EXCLUDEFROMCAPTURE},
    };
    if hwnd == 0 {
        return;
    }
    unsafe {
        let zone = RECT { left: zx, top: zy, right: zx + zw, bottom: zy + zh };
        let mon = MonitorFromRect(&zone, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(mon, &mut mi) == 0 {
            return;
        }
        let r = mi.rcWork;
        let (w, h) = (w.round() as i32, h.round() as i32);
        let gap = 10;
        let x = (zx + zw / 2 - w / 2).clamp(r.left + 8, (r.right - w - 8).max(r.left + 8));
        let y = if zy + zh + gap + h <= r.bottom - 8 {
            zy + zh + gap
        } else if zy - gap - h >= r.top + 8 {
            zy - gap - h
        } else {
            (zy + zh - h - gap).clamp(r.top + 8, (r.bottom - h - 8).max(r.top + 8))
        };
        let hw = hwnd as _;
        SetWindowDisplayAffinity(hw, WDA_EXCLUDEFROMCAPTURE);
        let round: u32 = 2; // DWMWCP_ROUND (Windows 11)
        DwmSetWindowAttribute(hw, 33, &round as *const u32 as _, 4); // DWMWA_WINDOW_CORNER_PREFERENCE
        SetWindowPos(hw, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
}

/// Cadre rouge autour de la zone, juste à l'extérieur : quatre fines fenêtres qui laissent passer les
/// clics et n'apparaissent pas dans les captures.
fn show_borders((x, y, w, h): (i32, i32, i32, i32)) -> Vec<isize> {
    use windows_sys::Win32::{
        Graphics::Gdi::CreateSolidBrush,
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    };
    const T: i32 = 3; // épaisseur
    let class = wide("ShirokapGifBorder");
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(DefWindowProcW),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: inst,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: CreateSolidBrush(0x0044_44EF), // rouge (0x00BBGGRR)
            lpszMenuName: std::ptr::null(),
            lpszClassName: class.as_ptr(),
        };
        RegisterClassW(&wc); // déjà enregistrée : sans effet
        let sides = [
            (x - T - 1, y - T - 1, w + 2 * T + 2, T),
            (x - T - 1, y + h + 1, w + 2 * T + 2, T),
            (x - T - 1, y - 1, T, h + 2),
            (x + w + 1, y - 1, T, h + 2),
        ];
        let ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED;
        let mut out = Vec::new();
        for (sx, sy, sw, sh) in sides {
            let hw = CreateWindowExW(ex, class.as_ptr(), std::ptr::null(), WS_POPUP, sx, sy, sw, sh, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
            if hw.is_null() {
                continue;
            }
            SetLayeredWindowAttributes(hw, 0, 230, LWA_ALPHA);
            SetWindowDisplayAffinity(hw, WDA_EXCLUDEFROMCAPTURE);
            ShowWindow(hw, SW_SHOWNOACTIVATE);
            out.push(hw as isize);
        }
        out
    }
}

fn hide_borders(b: &[isize]) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
    for &h in b {
        unsafe { ShowWindow(h as _, SW_HIDE) };
    }
}

fn close_borders(b: &mut Vec<isize>) {
    use windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow;
    for h in b.drain(..) {
        unsafe { DestroyWindow(h as _) };
    }
}

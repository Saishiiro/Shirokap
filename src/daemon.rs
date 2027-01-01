use crate::common::*;
use crate::i18n::*;
use global_hotkey::{hotkey::HotKey, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use image::RgbaImage;
use std::{
    collections::HashMap,
    ffi::c_void,
    mem::size_of,
    path::PathBuf,
    process::{Child, Command},
    sync::mpsc,
    time::{Duration, Instant, SystemTime},
};
use tao::event_loop::{ControlFlow, EventLoop};
use tray_icon::{
    menu::{CheckMenuItem, ContextMenu, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu},
    Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, POINT, RECT},
    Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS},
    Graphics::Gdi::InvalidateRect,
    System::Threading::{CreateMutexW, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION},
    UI::WindowsAndMessaging::{
        AllowSetForegroundWindow, EnumWindows, FindWindowW, GetCursorPos, GetForegroundWindow, GetWindowRect, GetWindowTextW,
        GetWindowThreadProcessId, IsWindowVisible, PostMessageW, SetForegroundWindow, WM_CLOSE,
    },
};

// capture, zone, fenêtre, dernière zone, galerie, zone→presse-papiers, pipette, OCR, GIF, clip, enregistrement
type Keys = [Option<HotKey>; HOTKEYS];
const GRAY: [u8; 3] = [128, 128, 128];
const GREEN: [u8; 3] = [34, 197, 94];
/// Pastille de l'icône du tray : aucune, vidéo prête (anneau), replay en cours (discrète), enregistrement (rouge).
#[derive(Clone, Copy, PartialEq)]
enum Dot {
    None,
    /// vidéo activée, rien ne tourne (le replay est coupé) : un raccourci lance l'enregistrement
    Ready,
    Buffer,
    Rec,
}

/// La pastille de l'icône selon l'état de la vidéo : enregistrement (rouge), replay (claire), vidéo
/// activée sans rien qui tourne (anneau clair), vidéo coupée (rien).
fn video_dot(st: crate::vidcfg::State, cfg: &Config) -> Dot {
    if st.rec_since.is_some() {
        Dot::Rec
    } else if st.buffer {
        Dot::Buffer
    } else if cfg.video && crate::obsrt::installed() {
        Dot::Ready
    } else {
        Dot::None
    }
}
const RES: [(u32, &str); 5] = [
    (0, "Résolution native"),
    (3840, "4K · 3840 px"),
    (2560, "1440p · 2560 px"),
    (1920, "1080p · 1920 px"),
    (1280, "720p · 1280 px"),
];
/// Choix des réglages du menu (mêmes valeurs que le menu moderne, voir trayui.rs).
/// Rangement en sous-dossiers, dans l'ordre de `Cmd::Folders`.
const FOLDERS: [&str; 3] = ["Aucun", "Par fenêtre", "Par mois"];
const MONS: [(&str, &str); 3] = [("primary", "Principal"), ("cursor", "Sous la souris"), ("all", "Tous")];
const DELAYS: [(u32, &str); 4] = [(0, "Aucun"), (3, "3 s"), (5, "5 s"), (10, "10 s")];
const EVERY: [(u32, &str); 4] = [(10, "10 s"), (30, "30 s"), (60, "1 min"), (300, "5 min")];

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Screen,
    Window,
    LastZone,
}

#[derive(Clone, PartialEq)]
enum Cmd {
    Gallery,
    Settings,
    SettingsSystem, // Paramètres > Système (exe déplacé : mettre à jour la tâche en administrateur)
    Snap(Mode),
    Delayed(Mode),
    Zone,
    ZoneClip,
    ZoneText,
    ZoneGif, // zone → GIF ; pendant un enregistrement : l'arrête
    Clip,          // vidéo : garder le replay dans un clip
    Record,        // vidéo : démarrer / arrêter l'enregistrement
    TogBuffer,     // vidéo : replay buffer, oui / non
    TogVideo,      // vidéo activée, oui / non (Réglages du tray)
    SettingsVideo, // Paramètres > Vidéo
    Pick,
    PinLast,
    TrashLast,
    Auto,
    Last,
    CopyLast,
    Folder,
    ConfigDir,
    LogsDir,
    Pause,
    Quit,
    RestartAdmin(bool), // relancer Shirokap en administrateur (tâche planifiée) ; vrai : rouvrir la galerie (sinon Paramètres > Système)
    TogAdmin,     // démarrer en administrateur (tâche planifiée), oui / non
    VideoRetry,   // la vidéo tourne sur une autre carte que celle attendue : la relancer
    AdminUpdate,  // la tâche lance un autre exe (celui-ci déplacé) : la faire pointer ici, puis redémarrer
    TogClip,
    TogSound,
    TogFlash,
    TogPreview,
    TogVPreview,   // aperçu flottant des clips et vidéos
    TogVNotify,    // notification discrète après un clip ou un enregistrement
    TogMic,        // micro dans les vidéos (pris en direct par l'enregistreur)
    Edit(String), // ouvrir l'éditeur sur cette capture (depuis l'aperçu flottant)
    Folders(u8), // sous-dossiers : 0 aucun, 1 par fenêtre, 2 par mois
    TogLoupe,
    Res(u32),
    Fmt(bool),     // vrai : JPEG
    Mon(usize),    // indice dans MONS
    Delay(u32),    // secondes avant la capture
    Every(u32),    // intervalle du timelapse
    Native(bool),  // style du menu : natif (vrai) ou moderne
    TogAutostart,
    SetDir,        // changer le dossier des captures
    Hotkey(usize), // changer un raccourci (petite fenêtre)
    Lang(usize),   // langue de l'interface (indice dans LANGUAGES)
}

/// Un Shirokap lancé par la tâche « en administrateur » depuis un autre emplacement tourne déjà.
fn other_instance_notice(other: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MB_TOPMOST};
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let text = trf(
        "Un autre Shirokap tourne déjà en tant qu'administrateur, lancé depuis cet emplacement :\n{0}\n\nPour utiliser celui-ci, quitte l'autre depuis son icône du tray, relance celui-ci, puis mets à jour le démarrage en tant qu'administrateur dans Paramètres › Système.",
        &[&other],
    );
    unsafe { MessageBoxW(std::ptr::null_mut(), w(&text).as_ptr(), w("Shirokap").as_ptr(), MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND | MB_TOPMOST) };
}

fn lock_name() -> Vec<u16> {
    "Local\\ShirokapDaemon".encode_utf16().chain([0]).collect()
}

/// Verrou « un seul Shirokap à la fois » : son handle, ou None si un autre tourne déjà.
fn lock_instance() -> Option<isize> {
    let name = lock_name();
    // lancé par la tâche « en administrateur » juste après l'ancien Shirokap : on lui laisse
    // quelques secondes pour finir de se fermer
    let tries = if std::env::args().any(|a| a == ELEVATED_ARG) { 50 } else { 1 };
    for i in 0..tries {
        if i > 0 {
            std::thread::sleep(Duration::from_millis(100));
        }
        unsafe {
            let h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            // pas de handle : refusé, le verrou existe et appartient à un Shirokap en administrateur
            if !h.is_null() {
                if GetLastError() != 183 {
                    return Some(h as isize); // pas ERROR_ALREADY_EXISTS : c'est nous
                }
                CloseHandle(h);
            }
        }
    }
    None
}

/// Un Shirokap tourne-t-il (dans le tray) ?
pub fn is_running() -> bool {
    use windows_sys::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
    unsafe {
        let h = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, lock_name().as_ptr());
        if !h.is_null() {
            CloseHandle(h);
            return true;
        }
        GetLastError() == 5 // ERROR_ACCESS_DENIED : il existe, pris par un Shirokap en administrateur
    }
}

/// Passe la main à un Shirokap en administrateur lancé par la tâche planifiée : rend le verrou, lance
/// la tâche et attend que le nouveau le reprenne. false (verrou repris) s'il n'a pas démarré.
fn hand_over_elevated(lock: &mut isize) -> bool {
    use windows_sys::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
    let name = lock_name();
    unsafe { CloseHandle(*lock as _) };
    if restart_elevated() {
        for _ in 0..50 {
            std::thread::sleep(Duration::from_millis(100));
            unsafe {
                let h = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, name.as_ptr());
                if !h.is_null() {
                    CloseHandle(h);
                    return true;
                }
                if GetLastError() == 5 {
                    return true; // ERROR_ACCESS_DENIED : il existe, pris par le Shirokap en administrateur
                }
            }
        }
    }
    match lock_instance() {
        Some(h) => {
            *lock = h;
            false
        }
        None => true, // un autre Shirokap l'a pris entre-temps
    }
}

/// Icône du tray = assets/logo.png (état normal), en gris (pause) ou teintée de vert (capture faite),
/// avec une pastille en bas à droite pendant le replay (petite, claire) ou un enregistrement (rouge), et
/// un anneau clair quand la vidéo est activée sans que rien ne tourne.
fn icon(rgb: [u8; 3], dot: Dot) -> Icon {
    let mut img = image::load_from_memory(include_bytes!("../assets/logo.png"))
        .map(|i| i.resize_exact(32, 32, image::imageops::FilterType::Lanczos3).to_rgba8())
        .unwrap_or_else(|_| RgbaImage::new(32, 32));
    let mix = |c: u8, t: u8| ((c as u16 + t as u16) / 2) as u8;
    for p in img.pixels_mut() {
        let [r, g, b, _] = p.0;
        if rgb == GRAY {
            let l = ((r as u16 + g as u16 + b as u16) / 3) as u8;
            p.0[..3].copy_from_slice(&[l, l, l]);
        } else if rgb == GREEN {
            p.0[..3].copy_from_slice(&[mix(r, GREEN[0]), mix(g, GREEN[1]), mix(b, GREEN[2])]);
        }
    }
    // pastille lissée : contour sombre (lisible sur une barre des tâches claire comme sombre), puis la couleur
    let (radius, fill) = match dot {
        Dot::None => (0.0, [0u8; 3]),
        Dot::Ready | Dot::Buffer => (5.0, [226, 232, 240]),
        Dot::Rec => (7.0, [239, 68, 68]),
    };
    // l'anneau : le centre reprend la couleur du contour
    let hole = if matches!(dot, Dot::Ready) { 2.4 } else { 0.0 };
    if radius > 0.0 {
        let c = 31.0 - radius - 1.5;
        for y in 0..32u32 {
            for x in 0..32u32 {
                let d = ((x as f32 + 0.5 - c).powi(2) + (y as f32 + 0.5 - c).powi(2)).sqrt();
                let edge = (radius + 1.5 - d + 0.5).clamp(0.0, 1.0); // contour
                let core = (radius - d + 0.5).clamp(0.0, 1.0) * if hole > 0.0 { (d - hole + 0.5).clamp(0.0, 1.0) } else { 1.0 };
                if edge <= 0.0 {
                    continue;
                }
                let p = img.get_pixel_mut(x, y);
                let col = [(fill[0] as f32 * core + 20.0 * (1.0 - core)) as u8, (fill[1] as f32 * core + 20.0 * (1.0 - core)) as u8, (fill[2] as f32 * core + 24.0 * (1.0 - core)) as u8];
                let a = p.0[3] as f32 / 255.0;
                for (ch, c) in p.0.iter_mut().zip(col) {
                    *ch = (c as f32 * edge + *ch as f32 * a * (1.0 - edge)) as u8;
                }
                p.0[3] = ((edge + a * (1.0 - edge)) * 255.0) as u8;
            }
        }
    }
    Icon::from_rgba(img.into_raw(), 32, 32).unwrap()
}

fn tooltip(cfg: &Config, keys: &Keys, paused: bool, auto: bool, last: Option<SystemTime>) -> String {
    if paused {
        return tr("Shirokap (en pause)").into();
    }
    let names = hotkey_names(cfg);
    let bad = names.iter().zip(keys.iter()).any(|(n, k)| !n.is_empty() && k.is_none());
    let mut t = format!(
        "Shirokap : {}{}{}",
        trf("{0} capture, {1} zone", &[&cfg.hotkey, &cfg.hotkey_region]),
        if auto { tr(" · timelapse actif") } else { "" },
        if bad { tr(" (un raccourci est indisponible)") } else { "" }
    );
    // vidéo : enregistrement en cours ou replay
    let v = crate::vidcfg::state();
    if let Some(since) = v.rec_since {
        let secs = SystemTime::now().duration_since(since).map(|d| d.as_secs()).unwrap_or(0);
        t.push('\n');
        t.push_str(&trf("Enregistrement en cours · {0}", &[&crate::vidcfg::clock(secs)]));
    } else if v.buffer {
        t.push('\n');
        t.push_str(&trf("Replay actif · {0} s", &[&cfg.video_buffer_secs]));
    }
    // dernière ligne : quand a été prise la dernière capture
    if let Some(l) = last {
        t.push('\n');
        t.push_str(&trf("Dernière capture : {0}", &[&ago(l)]));
    }
    // Windows coupe l'infobulle au-delà de 127 caractères
    if t.chars().count() > 127 {
        t = t.chars().take(126).collect::<String>() + "…";
    }
    t
}

/// Date de la capture la plus récente du dossier.
fn last_capture(cfg: &Config) -> Option<SystemTime> {
    list_items(&cfg.save_dir).iter().map(|i| i.modified).max()
}

/// Libère tous les raccourcis : Windows les rend aux autres programmes (raccourcis suspendus,
/// redémarrage en administrateur).
fn release_keys(m: &GlobalHotKeyManager, keys: &mut Keys) {
    for k in keys.iter_mut() {
        if let Some(h) = k.take() {
            let _ = m.unregister(h);
        }
    }
}

fn rebind(m: &GlobalHotKeyManager, keys: &mut Keys, cfg: &Config) {
    release_keys(m, keys);
    // ceux qu'on n'a pas pu enregistrer : notés pour la galerie, le menu et la fenêtre « Raccourci »
    let mut taken: Vec<String> = Vec::new();
    for (i, (k, s)) in keys.iter_mut().zip(hotkey_names(cfg)).enumerate() {
        if !hotkey_used(cfg, i) {
            continue; // raccourcis de la vidéo, quand elle est coupée
        }
        match s.parse::<HotKey>() {
            Ok(h) => match m.register(h) {
                Ok(()) => *k = Some(h),
                Err(global_hotkey::Error::AlreadyRegistered(_)) => {
                    log(&format!("hotkey already used by another program: {s}"));
                    taken.push(s.clone());
                }
                Err(e) => log(&format!("hotkey unavailable: {s} ({e})")),
            },
            Err(_) => {
                if !s.is_empty() {
                    log(&format!("invalid hotkey: {s}"));
                }
            }
        }
    }
    if taken.is_empty() {
        let _ = std::fs::remove_file(hotkeys_taken_path());
    } else {
        let _ = std::fs::write(hotkeys_taken_path(), taken.join("\n"));
    }
}

// ---------- menu du tray ----------
struct Items {
    header: MenuItem,
    today: MenuItem,
    snap: MenuItem,
    zone: MenuItem,
    zoneclip: MenuItem,
    zonetext: MenuItem,
    zonegif: MenuItem,
    pick: MenuItem,
    lastzone: MenuItem,
    gallery: MenuItem,
    v_clip: MenuItem,
    v_rec: MenuItem,
    v_buffer: CheckMenuItem,
    v_on: CheckMenuItem,
    v_preview: CheckMenuItem,
    v_notify: CheckMenuItem,
    v_mic: CheckMenuItem,
    v_retry: MenuItem,
    s_video: Submenu,
    auto: CheckMenuItem,
    pause: CheckMenuItem,
    clip: CheckMenuItem,
    sound: CheckMenuItem,
    flash: CheckMenuItem,
    preview: CheckMenuItem,
    folders: Vec<(u8, CheckMenuItem)>,
    loupe: CheckMenuItem,
    res: Vec<(u32, CheckMenuItem)>,
    d_screen: MenuItem,
    d_window: MenuItem,
    fmt: Vec<(bool, CheckMenuItem)>,
    mon: Vec<(&'static str, CheckMenuItem)>,
    delay: Vec<(u32, CheckMenuItem)>,
    every: Vec<(u32, CheckMenuItem)>,
    style: Vec<(bool, CheckMenuItem)>,
    autostart: CheckMenuItem,
    admin: CheckMenuItem,
    setdir: MenuItem,
    keys: Vec<MenuItem>,
    lang: Vec<(&'static str, CheckMenuItem)>,
    s_lang: Submenu,
    // sous-menus des choix : leur titre montre la valeur en cours (« Format · PNG »)
    s_fmt: Submenu,
    s_res: Submenu,
    s_mon: Submenu,
    s_delay: Submenu,
    s_every: Submenu,
    s_folders: Submenu,
    s_style: Submenu,
}

/// « 30 s », « 1 min », « 5 min ».
fn secs_label(s: u32) -> String {
    if s >= 60 && s.is_multiple_of(60) {
        format!("{} min", s / 60)
    } else {
        format!("{s} s")
    }
}

fn mi(cmds: &mut HashMap<MenuId, Cmd>, text: &str, cmd: Cmd) -> MenuItem {
    let m = MenuItem::new(text, true, None);
    cmds.insert(m.id().clone(), cmd);
    m
}
fn ck(cmds: &mut HashMap<MenuId, Cmd>, text: &str, checked: bool, cmd: Cmd) -> CheckMenuItem {
    let m = CheckMenuItem::new(text, true, checked, None);
    cmds.insert(m.id().clone(), cmd);
    m
}
/// Élément du menu natif dont le texte suit la langue.
enum Lbl {
    M(MenuItem),
    C(CheckMenuItem),
    S(Submenu),
}

fn relabel(list: &[(Lbl, &'static str)]) {
    for (item, key) in list {
        match item {
            Lbl::M(m) => m.set_text(tr(key)),
            Lbl::C(c) => c.set_text(tr(key)),
            Lbl::S(s) => s.set_text(tr(key)),
        }
    }
}

fn keyed(label: &str, key: &str) -> String {
    if key.is_empty() {
        label.to_string()
    } else {
        format!("{label}    ({key})")
    }
}

/// Met les textes et les cases du menu en accord avec la config.
fn sync(it: &Items, cfg: &Config, today: usize) {
    it.header.set_text(format!("Shirokap {}", env!("CARGO_PKG_VERSION")));
    it.today.set_text(today_label(today));
    it.snap.set_text(keyed(tr("Écran entier"), &cfg.hotkey));
    it.zone.set_text(keyed(tr("Zone…"), &cfg.hotkey_region));
    it.zoneclip.set_text(keyed(tr("Zone → presse-papiers"), &cfg.hotkey_region_clip));
    it.zonetext.set_text(keyed(tr("Zone → texte (OCR)"), &cfg.hotkey_ocr));
    it.zonegif.set_text(keyed(tr("Zone → GIF"), &cfg.hotkey_gif));
    it.pick.set_text(keyed(tr("Pipette : couleur sous le curseur (3 s)"), &cfg.hotkey_picker));
    it.lastzone.set_text(keyed(tr("Refaire la dernière zone"), &cfg.hotkey_last_region));
    it.gallery.set_text(keyed(tr("Ouvrir la galerie"), &cfg.hotkey_gallery));
    // vidéo : grisée tant qu'elle n'est pas activée dans les paramètres
    let video = cfg.video && crate::obsrt::installed();
    let vs = crate::vidcfg::state();
    it.v_clip.set_text(keyed(tr("Garder un clip"), &cfg.hotkey_clip));
    it.v_clip.set_enabled(video && vs.buffer);
    let rec_label = if vs.rec_since.is_some() { tr("Arrêter l'enregistrement") } else { tr("Démarrer l'enregistrement") };
    it.v_rec.set_text(keyed(rec_label, &cfg.hotkey_record));
    it.v_rec.set_enabled(video);
    it.v_buffer.set_text(tr("Replay buffer"));
    it.v_on.set_text(tr("Capture vidéo"));
    it.v_on.set_checked(video);
    it.v_preview.set_text(tr("Aperçu flottant des vidéos"));
    it.v_preview.set_checked(cfg.video_preview);
    it.v_preview.set_enabled(video);
    it.v_notify.set_text(tr("Notification discrète"));
    it.v_notify.set_checked(cfg.video_notify);
    it.v_notify.set_enabled(video);
    it.v_mic.set_text(tr("Micro"));
    it.v_mic.set_checked(cfg.video_mic);
    it.v_mic.set_enabled(video);
    // « Réessayer » : dans le menu seulement quand une autre carte que celle attendue encode
    let there = it.s_video.items().iter().any(|m| m.id() == it.v_retry.id());
    if vs.instead.is_empty() {
        if there {
            let _ = it.s_video.remove(&it.v_retry);
        }
    } else {
        it.v_retry.set_text(trf("Réessayer avec {0}", &[&crate::vidcfg::card_name(vs.instead)]));
        if !there {
            let _ = it.s_video.append(&it.v_retry);
        }
    }
    it.v_buffer.set_checked(cfg.video_buffer);
    it.v_buffer.set_enabled(video);
    it.s_video.set_text(if vs.rec_since.is_some() { format!("{} · ● {}", tr("Vidéo"), tr("REC")) } else { tr("Vidéo").to_string() });
    it.clip.set_checked(cfg.clipboard);
    it.sound.set_checked(cfg.sound);
    it.flash.set_checked(cfg.flash);
    it.preview.set_checked(cfg.preview);
    // sous-dossiers : un seul rangement à la fois
    let fmode = if cfg.folder_per_window { 1 } else if cfg.folder_per_month { 2 } else { 0 };
    for (m, c) in &it.folders {
        c.set_checked(*m == fmode);
    }
    it.s_folders.set_text(format!("{} · {}", tr("Sous-dossiers"), tr(FOLDERS[fmode as usize])));
    it.loupe.set_checked(cfg.loupe);
    for (w, c) in &it.res {
        c.set_checked(*w == cfg.target_width);
    }
    let later = delayed_secs(cfg);
    it.d_screen.set_text(trf("Écran dans {0} s", &[&later]));
    it.d_window.set_text(trf("Fenêtre active dans {0} s", &[&later]));
    let jpg = cfg.format == "jpg";
    for (j, c) in &it.fmt {
        c.set_checked(*j == jpg);
    }
    it.s_fmt.set_text(format!("{} · {}", tr("Format"), if jpg { "JPEG" } else { "PNG" }));
    let res = RES.iter().find(|r| r.0 == cfg.target_width).map(|r| tr(r.1).to_string()).unwrap_or_else(|| format!("{} px", cfg.target_width));
    it.s_res.set_text(format!("{} · {}", tr("Résolution"), res));
    for (m, c) in &it.mon {
        c.set_checked(*m == cfg.monitor_mode);
    }
    let mon = MONS.iter().find(|m| m.0 == cfg.monitor_mode).map(|m| tr(m.1)).unwrap_or("");
    it.s_mon.set_text(format!("{} · {}", tr("Écran"), mon));
    for (d, c) in &it.delay {
        c.set_checked(*d == cfg.delay_secs);
    }
    let delay = if cfg.delay_secs == 0 { tr("Aucun").to_string() } else { secs_label(cfg.delay_secs) };
    it.s_delay.set_text(format!("{} · {}", tr("Délai"), delay));
    for (i, c) in &it.every {
        c.set_checked(*i == cfg.interval_secs);
    }
    it.s_every.set_text(format!("{} · {}", tr("Timelapse"), secs_label(cfg.interval_secs)));
    let native = cfg.tray_menu == "native";
    for (n, c) in &it.style {
        c.set_checked(*n == native);
    }
    it.s_style.set_text(format!("{} · {}", tr("Menu"), if native { tr("Système") } else { tr("Moderne") }));
    it.autostart.set_checked(autostart_enabled());
    sync_admin(it);
    it.setdir.set_text(tr("Changer le dossier des captures…"));
    let lang_name = |code: &str| match LANGUAGES.iter().find(|l| l.0 == code) {
        Some(("auto", _, _)) | None => tr("Automatique (langue de Windows)").to_string(),
        Some((_, n, _)) => n.to_string(),
    };
    for (code, c) in &it.lang {
        c.set_text(lang_name(code));
        c.set_checked(*code == cfg.language);
    }
    it.s_lang.set_text(format!("{} · {}", tr("Langue"), lang_name(&cfg.language)));
    let mut c = cfg.clone();
    // raccourcis refusés au dernier enregistrement (pris par un autre programme)
    let taken = std::fs::read_to_string(hotkeys_taken_path()).unwrap_or_default();
    for (i, m) in it.keys.iter().enumerate() {
        let (name, _) = crate::gallery::keywin::HOTKEYS[i];
        let k = crate::gallery::keywin::hotkey_of(&mut c, i).clone();
        let hint = if k.is_empty() {
            tr("désactivé").to_string()
        } else if taken.lines().any(|l| l.trim() == k) {
            format!("⚠ {} · {}", k, tr("déjà pris"))
        } else {
            k
        };
        m.set_text(keyed(tr(name), &hint));
    }
}

fn persist(cfg: &Config, mtime: &mut Option<SystemTime>) {
    cfg.save();
    *mtime = config_mtime(); // évite de recharger notre propre modification
}

// ---------- capture ----------
fn active_title() -> String {
    let mut buf = [0u16; 256];
    let n = unsafe { GetWindowTextW(GetForegroundWindow(), buf.as_mut_ptr(), 256) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// Nom du programme de la fenêtre active, sans « .exe » (« chrome », « notepad »…), pour {app}.
fn active_app() -> String {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut pid) };
    exe_of(pid)
        .and_then(|p| std::path::Path::new(&p).file_stem().map(|s| s.to_string_lossy().to_string()))
        .unwrap_or_default()
}

fn grab_at(x: i32, y: i32, cursor: bool) -> Option<RgbaImage> {
    crate::capture::monitor(&xcap::Monitor::from_point(x, y).ok()?, cursor)
}

fn grab_last_zone(cursor: bool) -> Option<RgbaImage> {
    let (x, y, w, h, mx, my) = load_last_region()?;
    let img = grab_at(mx, my, cursor)?; // l'écran où la zone avait été tracée
    if x + w > img.width() || y + h > img.height() {
        return None; // la résolution a changé depuis
    }
    Some(image::imageops::crop_imm(&img, x, y, w, h).to_image())
}

fn grab_all(cursor: bool) -> Option<RgbaImage> {
    let mut shots = Vec::new();
    for m in xcap::Monitor::all().ok()? {
        if let (Ok(x), Ok(y), Some(img)) = (m.x(), m.y(), crate::capture::monitor(&m, cursor)) {
            shots.push((x, y, img));
        }
    }
    let minx = shots.iter().map(|s| s.0).min()?;
    let miny = shots.iter().map(|s| s.1).min()?;
    let w = shots.iter().map(|s| s.0 - minx + s.2.width() as i32).max()? as u32;
    let h = shots.iter().map(|s| s.1 - miny + s.2.height() as i32).max()? as u32;
    let mut canvas = RgbaImage::new(w, h);
    for (x, y, img) in &shots {
        image::imageops::replace(&mut canvas, img, (*x - minx) as i64, (*y - miny) as i64);
    }
    Some(canvas)
}

fn grab_window(cursor: bool) -> Option<RgbaImage> {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe {
        let h = GetForegroundWindow();
        let ok = DwmGetWindowAttribute(
            h,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            &mut r as *mut RECT as *mut c_void,
            size_of::<RECT>() as u32,
        ) == 0;
        if !ok && GetWindowRect(h, &mut r) == 0 {
            return None;
        }
    }
    if r.right <= r.left || r.bottom <= r.top {
        return None;
    }
    let mon = xcap::Monitor::from_point((r.left + r.right) / 2, (r.top + r.bottom) / 2).ok()?;
    let (mx, my) = (mon.x().ok()?, mon.y().ok()?);
    let img = crate::capture::monitor(&mon, cursor)?;
    let x = (r.left - mx).max(0) as u32;
    let y = (r.top - my).max(0) as u32;
    let w = ((r.right - r.left) as u32).min(img.width().saturating_sub(x));
    let h = ((r.bottom - r.top) as u32).min(img.height().saturating_sub(y));
    if w < 8 || h < 8 {
        return None;
    }
    Some(image::imageops::crop_imm(&img, x, y, w, h).to_image())
}

fn grab(cfg: &Config, mode: Mode) -> Option<RgbaImage> {
    match mode {
        Mode::Window => grab_window(cfg.cursor),
        Mode::LastZone => grab_last_zone(cfg.cursor),
        Mode::Screen => match cfg.monitor_mode.as_str() {
            "all" => grab_all(cfg.cursor),
            "cursor" => {
                let mut p = POINT { x: 0, y: 0 };
                unsafe { GetCursorPos(&mut p) };
                grab_at(p.x, p.y, cfg.cursor)
            }
            _ => grab_at(0, 0, cfg.cursor), // l'écran principal contient toujours (0,0)
        },
    }
}

/// Chaque capture a son fil, de la prise de l'image à son écriture (lourde en 4K) : plusieurs appuis rapides
/// donnent chacun l'écran au moment de l'appui, sans attendre la capture d'avant, et le tray ne se bloque
/// jamais. `quiet` = pas de clignotement du tray (timelapse).
fn shoot(cfg: &Config, mode: Mode, tx: &mpsc::Sender<bool>, quiet: bool) {
    let title = active_title();
    if is_blocked(&cfg.blocklist, &title) {
        return; // fenêtre sensible : on ne capture pas
    }
    let app = active_app();
    // pendant une capture, on quitte le mode efficacité : la capture et l'encodage vont à pleine vitesse
    set_efficiency(false);
    let (cfg, tx) = (cfg.clone(), tx.clone());
    SAVING.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    std::thread::spawn(move || {
        let img = grab(&cfg, mode);
        if img.is_none() {
            log("capture failed: the screen could not be read");
        }
        let path = img.and_then(|i| finish(&cfg, opaque(i), &title, &app));
        let last = SAVING.fetch_sub(1, std::sync::atomic::Ordering::AcqRel) == 1;
        if let Some(path) = path {
            if cfg.sound {
                beep(false);
            }
            let _ = tx.send(!quiet);
            if !quiet {
                show_preview(&cfg, &path); // pas pendant un timelapse
            }
        }
        // plus aucune capture en cours : on ralentit et on rend la mémoire
        if last {
            set_efficiency(true);
            trim_memory();
        }
    });
}

/// Captures en cours (prise ou enregistrement).
static SAVING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Avant de quitter : une capture faite juste avant finit de s'écrire (5 s au plus), sinon elle était perdue.
fn wait_for_captures() {
    let end = Instant::now() + Duration::from_secs(5);
    while SAVING.load(std::sync::atomic::Ordering::Acquire) > 0 && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Copie la couleur (#RRGGBB) du pixel sous le curseur dans le presse-papiers.
fn do_pick(it: &Items) -> bool {
    let hex = (|| -> Option<String> {
        let mut p = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut p) };
        let mon = xcap::Monitor::from_point(p.x, p.y).ok()?;
        let (mx, my) = (mon.x().ok()?, mon.y().ok()?);
        let img = crate::capture::monitor(&mon, false)?; // la couleur sous le pointeur, pas la sienne
        let (x, y) = ((p.x - mx).max(0) as u32, (p.y - my).max(0) as u32);
        if x >= img.width() || y >= img.height() {
            return None;
        }
        let c = img.get_pixel(x, y).0;
        Some(format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]))
    })();
    trim_memory(); // la capture de l'écran n'a servi qu'à lire un pixel
    match hex {
        Some(h) => {
            copy_text(&h);
            it.today.set_text(trf("Couleur copiée : {0}", &[&h]));
            true
        }
        None => false,
    }
}

fn auto_cfg(cfg: &Config) -> Config {
    let mut c = cfg.clone();
    c.clipboard = false;
    c.sound = false;
    c.folder_per_kind = false; // (le timelapse a son dossier)
    c.folder_per_window = false;
    c.folder_per_month = false;
    c.save_dir = PathBuf::from(&cfg.save_dir).join("Timelapse").display().to_string();
    // triées par nom, les images doivent rester dans l'ordre (pour en faire une vidéo) : sans heure ni numéro
    // dans le modèle, « programme_date » mélangerait tout
    if !c.name_template.contains("{time}") && !c.name_template.contains("{n}") {
        c.name_template = "{date}_{time}".into();
    }
    c
}

fn trigger(cfg: &Config, mode: Mode, tx: &mpsc::Sender<bool>, pending: &mut Option<(Instant, Mode)>) {
    if cfg.delay_secs == 0 {
        shoot(cfg, mode, tx, false);
    } else {
        *pending = Some((Instant::now() + Duration::from_secs(cfg.delay_secs as u64), mode));
    }
}

// ---------- processus enfants ----------
fn running(child: &mut Option<Child>) -> bool {
    matches!(child.as_mut().map(|c| c.try_wait()), Some(Ok(None)))
}

fn focus_gallery() {
    let t: Vec<u16> = "Shirokap".encode_utf16().chain([0]).collect();
    allow_foreground();
    unsafe {
        let h = FindWindowW(std::ptr::null(), t.as_ptr());
        if !h.is_null() {
            unminimize(h as isize);
            SetForegroundWindow(h);
            InvalidateRect(h, std::ptr::null(), 0); // la fait se redessiner (et lire une éventuelle demande)
        }
    }
}

/// Ouvre l'éditeur de la galerie sur la capture `path` (galerie déjà ouverte ou non).
fn open_editor(child: &mut Option<Child>, path: &str) {
    if running(child) {
        write_shared(&gallery_cmd_path(), &format!("edit:{path}"));
        focus_gallery();
        return;
    }
    *child = spawn_self(&["--gui", "--edit", path]);
}

fn open_gallery(child: &mut Option<Child>, settings: bool) {
    if running(child) {
        // la galerie déjà ouverte lit ce fichier : elle passe au premier plan (et sur les paramètres)
        write_shared(&gallery_cmd_path(), if settings { "settings" } else { "show" });
        focus_gallery();
        return;
    }
    let args: &[&str] = if settings { &["--gui", "--settings"] } else { &["--gui"] };
    *child = spawn_self(args);
}

/// « Démarrer en tant qu'administrateur » du menu système : coché s'il est actif pour cet exe ; si la tâche
/// lance un autre exe (celui-ci a été déplacé), décoché et libellé « à mettre à jour » (le cocher la
/// met à jour, puis Shirokap redémarre en administrateur).
fn sync_admin(it: &Items) {
    let (on, moved) = admin_start_state();
    it.admin.set_checked(on);
    it.admin.set_text(if moved { tr("Démarrer en tant qu'administrateur : à mettre à jour (exe déplacé)") } else { tr("Démarrer en tant qu'administrateur") });
}

/// Zone → GIF : choisir une zone à enregistrer ; si un enregistrement est en cours, l'arrêter (le GIF
/// est enregistré).
fn zone_gif(cfg: &Config, region: &mut Option<Child>) {
    if crate::gif::recording() {
        crate::gif::request_stop();
    } else {
        open_region(cfg, region, "--region-gif");
    }
}

/// Ouvre la sélection de zone ; `kind` : "--region" (capture), "--region-clip" (presse-papiers) ou "--region-text" (texte).
fn open_region(cfg: &Config, child: &mut Option<Child>, kind: &str) {
    if running(child) {
        return;
    }
    let title = active_title();
    if is_blocked(&cfg.blocklist, &title) {
        return;
    }
    let t = clean(&title, 40);
    let app = active_app();
    *child = spawn_self(&[kind, t.as_str(), app.as_str()]);
}

/// Ouvre le menu moderne (un petit processus avec une fenêtre dessinée aux couleurs de l'appli).
fn open_popup(child: &mut Option<Child>, x: i32, y: i32, paused: bool, auto: bool) {
    if running(child) {
        return;
    }
    let _ = std::fs::remove_file(popup_cmd_path()); // pas de vieille commande oubliée
    let (xs, ys) = (x.to_string(), y.to_string());
    *child = spawn_self(&["--menu", xs.as_str(), ys.as_str(), if paused { "1" } else { "0" }, if auto { "1" } else { "0" }]);
    if let Some(c) = child {
        unsafe { AllowSetForegroundWindow(c.id()) }; // lui permet de prendre le focus
    }
}

/// Chemin complet de l'exécutable d'un processus (en minuscules), ou None si inaccessible.
pub(crate) fn exe_of(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut n);
        CloseHandle(h);
        if ok == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..n as usize]).to_lowercase())
    }
}

/// Nom de la classe d'une fenêtre.
fn class_of(h: *mut c_void) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetClassNameW(h, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// Fenêtres visibles des autres processus Shirokap (galerie, zone, captures épinglées…).
struct Scan {
    me: String,
    now: String,
    my_pid: u32,
    ours: HashMap<u32, bool>,
    wins: Vec<*mut c_void>,
}

unsafe extern "system" fn scan_window(h: *mut c_void, lp: isize) -> i32 {
    let s = &mut *(lp as *mut Scan);
    let mut pid = 0u32;
    GetWindowThreadProcessId(h, &mut pid);
    if pid != 0 && pid != s.my_pid && IsWindowVisible(h) != 0 {
        let (me, now) = (s.me.clone(), s.now.clone());
        let ours = *s.ours.entry(pid).or_insert_with(|| exe_of(pid).is_some_and(|e| e == me || e == now));
        // sauf la fenêtre invisible qui réveille les autres (winit) : sans elle, une fenêtre qui finit un
        // travail avant de se fermer restait figée
        if ours && !class_of(h).ends_with("Thread Event Target") {
            s.wins.push(h);
        }
    }
    1 // continuer l'énumération
}

/// « Quitter » ferme toute l'appli : on demande poliment aux fenêtres de se fermer (comme le bouton ✕,
/// la galerie enregistre donc son état), puis on arrête au bout de 10 s celles qu'on a lancées et qui traînent :
/// la galerie se ferme aussitôt, sauf si elle termine un GIF, une image ou l'arrêt d'un export (voir
/// `MediaEdit::stop_work`).
fn close_app_windows(children: &mut [&mut Option<Child>]) {
    // l'exe de lancement, et son emplacement actuel s'il a été déplacé depuis (fenêtres lancées après)
    let low = |p: Option<PathBuf>| p.map(|p| p.display().to_string().to_lowercase()).unwrap_or_default();
    let me = low(std::env::current_exe().ok());
    let now = low(self_exe());
    if !me.is_empty() {
        let mut s = Scan { me, now, my_pid: std::process::id(), ours: HashMap::new(), wins: Vec::new() };
        unsafe {
            EnumWindows(Some(scan_window), &mut s as *mut Scan as isize);
            for &h in &s.wins {
                PostMessageW(h, WM_CLOSE, 0, 0);
            }
        }
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    for c in children.iter_mut() {
        while running(c) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        if running(c) {
            if let Some(ch) = c.as_mut() {
                let _ = ch.kill();
                log("a window did not close in time when quitting: process stopped");
            }
        }
        **c = None;
    }
}

fn parse_cmd(t: &str) -> Option<Cmd> {
    Some(match t.trim() {
        "gallery" => Cmd::Gallery,
        "settings" => Cmd::Settings,
        "settings_system" => Cmd::SettingsSystem,
        "snap" => Cmd::Snap(Mode::Screen),
        "snap_last" => Cmd::Snap(Mode::LastZone),
        "delayed_screen" => Cmd::Delayed(Mode::Screen),
        "delayed_window" => Cmd::Delayed(Mode::Window),
        "zone" => Cmd::Zone,
        "zone_clip" => Cmd::ZoneClip,
        "zone_text" => Cmd::ZoneText,
        "zone_gif" => Cmd::ZoneGif,
        "clip" => Cmd::Clip,
        "record" => Cmd::Record,
        "tog_buffer" => Cmd::TogBuffer,
        "tog_video" => Cmd::TogVideo,
        "settings_video" => Cmd::SettingsVideo,
        "pick" => Cmd::Pick,
        "pin_last" => Cmd::PinLast,
        "trash_last" => Cmd::TrashLast,
        "auto" => Cmd::Auto,
        "last" => Cmd::Last,
        "copy_last" => Cmd::CopyLast,
        "folder" => Cmd::Folder,
        "config_dir" => Cmd::ConfigDir,
        "logs_dir" => Cmd::LogsDir,
        "pause" => Cmd::Pause,
        "quit" => Cmd::Quit,
        "restart_admin" => Cmd::RestartAdmin(false),
        "restart_admin:gallery" => Cmd::RestartAdmin(true),
        "tog_admin" => Cmd::TogAdmin,
        "admin_update" => Cmd::AdminUpdate,
        "video_retry" => Cmd::VideoRetry,
        "tog_clip" => Cmd::TogClip,
        "tog_sound" => Cmd::TogSound,
        "tog_flash" => Cmd::TogFlash,
        "tog_preview" => Cmd::TogPreview,
        "tog_vpreview" => Cmd::TogVPreview,
        "tog_vnotify" => Cmd::TogVNotify,
        "tog_mic" => Cmd::TogMic,
        s if s.starts_with("edit:") => Cmd::Edit(s[5..].to_string()),
        "folders:none" => Cmd::Folders(0),
        "folders:window" => Cmd::Folders(1),
        "folders:month" => Cmd::Folders(2),
        "tog_loupe" => Cmd::TogLoupe,
        s if s.starts_with("res:") => Cmd::Res(s[4..].parse().ok()?),
        "fmt:png" => Cmd::Fmt(false),
        "fmt:jpg" => Cmd::Fmt(true),
        s if s.starts_with("mon:") => Cmd::Mon(MONS.iter().position(|m| m.0 == &s[4..])?),
        s if s.starts_with("delay:") => Cmd::Delay(s[6..].parse().ok()?),
        s if s.starts_with("every:") => Cmd::Every(s[6..].parse().ok()?),
        "menu:native" => Cmd::Native(true),
        "menu:modern" => Cmd::Native(false),
        "tog_autostart" => Cmd::TogAutostart,
        "set_dir" => Cmd::SetDir,
        s if s.starts_with("hk:") => Cmd::Hotkey(s[3..].parse().ok()?),
        s if s.starts_with("lang:") => Cmd::Lang(LANGUAGES.iter().position(|l| l.0 == &s[5..])?),
        _ => return None,
    })
}

/// Petite notification discrète (fenêtre à part, voir toast.rs). `kind` : « ok », « rec », « err », « info ».
fn toast(kind: &str, title: &str, sub: &str) {
    let _ = spawn_self(&["--toast", kind, title, sub]);
}

/// Titre et programme de la fenêtre active, pour nommer une vidéo ; rien si elle ne doit pas être filmée.
fn video_name(cfg: &Config) -> (String, String) {
    let title = active_title();
    if is_blocked(&cfg.blocklist_video, &title) {
        return Default::default();
    }
    (title, active_app())
}

/// Raccourci ou menu « Garder un clip ».
fn video_clip(video: &mut crate::vidctl::VideoCtl, cfg: &Config) {
    if !cfg.video || !crate::obsrt::installed() {
        return;
    }
    if video.buffer_starting() {
        toast("info", tr("Le replay démarre"), tr("Réessaie dans un instant."));
        return;
    }
    let (title, app) = video_name(cfg);
    if !video.clip(&title, &app) {
        toast("info", tr("Le replay n'est pas actif"), tr("Active le « Replay buffer » dans Paramètres › Vidéo."));
    }
}

/// Raccourci ou menu « Enregistrer » : démarre ou arrête l'enregistrement, après un compte à rebours si
/// l'option est activée (un deuxième appui l'annule).
fn ask_rec(video: &mut crate::vidctl::VideoCtl, cfg: &Config) {
    if video.counting() {
        video.cancel_count();
        toast("info", tr("Enregistrement annulé"), "");
    } else if !video.recording() && cfg.video_countdown && video.count_down(cfg, Duration::from_millis(3200)) {
        let sub = if cfg.hotkey_record.is_empty() { String::new() } else { trf("{0} pour annuler", &[&cfg.hotkey_record]) };
        toast("count", tr("L'enregistrement va commencer"), &sub);
    } else {
        toggle_rec(video, cfg);
    }
}

/// Démarre ou arrête l'enregistrement. Le bip de début passe avant : joué une fois l'enregistrement
/// lancé, il finissait au début de la vidéo (le son du PC est enregistré).
fn toggle_rec(video: &mut crate::vidctl::VideoCtl, cfg: &Config) {
    let (title, app) = video_name(cfg);
    if !video.recording() && cfg.sound && cfg.video && crate::obsrt::installed() {
        video_sound(VideoSound::RecStart); // jusqu'au bout (un quart de seconde)
        std::thread::sleep(Duration::from_millis(150)); // le temps qu'il sorte des haut-parleurs
    }
    video.toggle_rec(cfg, &title, &app);
}

/// « Disque presque plein : il reste 3,2 Go », s'il reste moins de 5 Go là où vont les vidéos.
fn low_disk(path: &std::path::Path) -> Option<String> {
    let (free, _) = disk_space(path).filter(|d| disk_low(d.0))?;
    Some(trf("Disque presque plein : il reste {0}", &[&disk_size(free)]))
}

/// Ce que l'enregistreur annonce : bip, notification, clignotement de l'icône.
fn video_event(ev: crate::vidctl::Event, cfg: &Config) -> bool {
    use crate::vidctl::Event;
    // le bip des captures reste pour les captures ; la vidéo a ses propres sons
    let beep_now = |s: VideoSound| {
        if cfg.sound {
            std::thread::spawn(move || video_sound(s));
        }
    };
    match ev {
        Event::Ready(_) => false,
        // un problème : toujours signalé
        Event::Instead(wanted, used) => {
            let name = crate::vidcfg::card_name;
            toast("info", &trf("La carte {0} ne répond pas", &[&name(&wanted)]), &trf("Vidéo encodée par : {0}. Pour réessayer : Paramètres › Vidéo.", &[&name(&used)]));
            false
        }
        Event::Clip(path, secs, size, full) => {
            beep_now(VideoSound::Clip);
            show_preview(cfg, &path); // si l'aperçu des vidéos est activé
            if cfg.video_copy {
                copy_files(std::slice::from_ref(&path));
            }
            if cfg.video_notify {
                let mut sub = format!("{} · {}", crate::vidcfg::clock(secs), human(size));
                if full {
                    sub = format!("{sub} · {}", tr("mémoire du replay pleine"));
                }
                if let Some(low) = low_disk(&path) {
                    sub = format!("{sub} · {low}");
                }
                toast("ok", tr("Clip enregistré"), &sub);
            }
            true
        }
        Event::Recording => {
            // le bip de début a déjà sonné, avant le lancement (voir `toggle_rec`)
            if let Some(low) = low_disk(std::path::Path::new(&cfg.save_dir)) {
                toast("info", tr("Enregistrement en cours"), &low); // un problème : toujours signalé
            } else if cfg.video_notify {
                let sub = if cfg.hotkey_record.is_empty() { String::new() } else { trf("{0} pour arrêter", &[&cfg.hotkey_record]) };
                toast("rec", tr("Enregistrement en cours"), &sub);
            }
            false
        }
        Event::Saved(path, secs, size) => {
            beep_now(VideoSound::RecStop);
            show_preview(cfg, &path);
            if cfg.video_copy {
                copy_files(std::slice::from_ref(&path));
            }
            if cfg.video_notify {
                let mut sub = format!("{} · {}", crate::vidcfg::clock(secs), human(size));
                if let Some(low) = low_disk(&path) {
                    sub = format!("{sub} · {low}");
                }
                toast("ok", tr("Vidéo enregistrée"), &sub);
            }
            true
        }
        // les problèmes sont toujours signalés, même sans notifications
        Event::Full => {
            toast("info", tr("Enregistrement arrêté et sauvegardé"), &low_disk(std::path::Path::new(&cfg.save_dir)).unwrap_or_default());
            false
        }
        Event::Error(what) if what == "short" => {
            toast("info", tr("Enregistrement trop court"), tr("La vidéo n'a pas pu être lue : rien n'a été gardé."));
            false
        }
        Event::Error(what) => {
            let title = match what.as_str() {
                "clip" => tr("Impossible de garder le clip"),
                "rec" => tr("Enregistrement impossible"),
                "start" => tr("La vidéo n'a pas pu démarrer"),
                _ => tr("La vidéo s'est arrêtée"),
            };
            toast("err", title, tr("Les détails sont dans le journal (Paramètres › Système)."));
            false
        }
    }
}

pub fn run() {
    let by_task = std::env::args().any(|a| a == ELEVATED_ARG);
    let by_windows = std::env::args().any(|a| a == STARTUP_ARG);
    let _ = self_exe(); // garde la trace de l'exe : il peut être déplacé pendant que Shirokap tourne
    let Some(mut lock) = lock_instance() else {
        // déjà lancé : on montre sa galerie (rien si c'est Windows ou la tâche « en administrateur » qui relance)
        if by_task || by_windows {
            return;
        }
        allow_foreground(); // la fenêtre que le Shirokap en cours va ouvrir peut passer au premier plan
        if admin_task_exists() {
            if let Some(other) = admin_task_other() {
                if std::path::Path::new(&other).exists() {
                    // la tâche lance un AUTRE exe (ancienne version portable gardée ailleurs) : on le dit,
                    // sinon on croirait avoir lancé celui-ci
                    other_instance_notice(&other);
                    return;
                }
                // l'exe que lance la tâche n'existe plus : c'est sans doute celui-ci, déplacé pendant qu'il
                // tournait. La galerie du Shirokap en cours s'ouvre et propose de mettre la tâche à jour.
            }
        }
        send_to_daemon("gallery");
        return;
    };
    // lancé à la main, avec l'option « Ouvrir la fenêtre au lancement » : la fenêtre s'ouvrira une fois le tray
    // prêt, même si la tâche en administrateur prend le relais juste après
    if !by_task && !by_windows && Config::load().open_at_launch {
        allow_foreground();
        let _ = std::fs::write(reopen_settings_path(), "launch");
    }
    // « En tant qu'administrateur » activé, mais Shirokap lancé normalement (menu Démarrer, installateur) :
    // la tâche planifiée le relance en administrateur, sans confirmation. Si elle lance un autre exe,
    // on reste ici sans droits administrateur, dans le tray seulement : le tray permet de la mettre à
    // jour, et la galerie le signale quand on l'ouvre.
    if !by_task && admin_task_exists() {
        if let Some(other) = admin_task_other() {
            log(&format!("the administrator task starts another Shirokap ({other}): running without administrator rights"));
        } else if !is_elevated() {
            if hand_over_elevated(&mut lock) {
                return;
            }
            log("the administrator task did not start: running without administrator rights");
        }
    }
    let mut cfg = Config::load();
    if !config_path().exists() {
        cfg.save();
    }
    let mut mtime = config_mtime();
    // le processus du tray ne fait presque rien en attendant un raccourci : mode efficacité de Windows 11
    set_efficiency(true);
    if run_key_enabled() {
        set_run_key(true); // remet à jour le chemin si l'exe a été déplacé ou recompilé
    }

    let event_loop = EventLoop::new();
    let mgr = GlobalHotKeyManager::new().unwrap();
    let mut keys: Keys = [None; HOTKEYS];
    rebind(&mgr, &mut keys, &cfg);

    // ----- menu -----
    let mut cmds: HashMap<MenuId, Cmd> = HashMap::new();
    let res: Vec<(u32, CheckMenuItem)> =
        RES.iter().map(|(w, label)| (*w, ck(&mut cmds, tr(label), false, Cmd::Res(*w)))).collect();
    let it = Items {
        header: MenuItem::new("Shirokap", false, None),
        today: MenuItem::new("", false, None),
        snap: mi(&mut cmds, tr("Écran entier"), Cmd::Snap(Mode::Screen)),
        zone: mi(&mut cmds, tr("Zone…"), Cmd::Zone),
        zoneclip: mi(&mut cmds, tr("Zone → presse-papiers"), Cmd::ZoneClip),
        zonetext: mi(&mut cmds, tr("Zone → texte (OCR)"), Cmd::ZoneText),
        zonegif: mi(&mut cmds, tr("Zone → GIF"), Cmd::ZoneGif),
        pick: mi(&mut cmds, tr("Pipette"), Cmd::Pick),
        lastzone: mi(&mut cmds, tr("Refaire la dernière zone"), Cmd::Snap(Mode::LastZone)),
        gallery: mi(&mut cmds, tr("Ouvrir la galerie"), Cmd::Gallery),
        v_clip: mi(&mut cmds, tr("Garder un clip"), Cmd::Clip),
        v_rec: mi(&mut cmds, tr("Démarrer l'enregistrement"), Cmd::Record),
        v_buffer: ck(&mut cmds, tr("Replay buffer"), false, Cmd::TogBuffer),
        v_on: ck(&mut cmds, tr("Capture vidéo"), false, Cmd::TogVideo),
        v_preview: ck(&mut cmds, tr("Aperçu flottant des vidéos"), false, Cmd::TogVPreview),
        v_notify: ck(&mut cmds, tr("Notification discrète"), false, Cmd::TogVNotify),
        v_mic: ck(&mut cmds, tr("Micro"), false, Cmd::TogMic),
        v_retry: mi(&mut cmds, "", Cmd::VideoRetry),
        s_video: Submenu::new(tr("Vidéo"), true),
        auto: ck(&mut cmds, tr("Capture automatique (timelapse)"), false, Cmd::Auto),
        pause: ck(&mut cmds, tr("Suspendre les raccourcis"), false, Cmd::Pause),
        clip: ck(&mut cmds, tr("Copier dans le presse-papiers"), false, Cmd::TogClip),
        sound: ck(&mut cmds, tr("Bip sonore"), false, Cmd::TogSound),
        flash: ck(&mut cmds, tr("Clignotement de l'icône"), false, Cmd::TogFlash),
        preview: ck(&mut cmds, tr("Aperçu flottant"), false, Cmd::TogPreview),
        folders: (0..3u8).map(|m| (m, ck(&mut cmds, tr(FOLDERS[m as usize]), false, Cmd::Folders(m)))).collect(),
        loupe: ck(&mut cmds, tr("Loupe pendant la sélection"), false, Cmd::TogLoupe),
        res,
        d_screen: mi(&mut cmds, "", Cmd::Delayed(Mode::Screen)),
        d_window: mi(&mut cmds, "", Cmd::Delayed(Mode::Window)),
        fmt: vec![(false, ck(&mut cmds, "PNG", false, Cmd::Fmt(false))), (true, ck(&mut cmds, "JPEG", false, Cmd::Fmt(true)))],
        mon: MONS.iter().enumerate().map(|(i, (m, l))| (*m, ck(&mut cmds, tr(l), false, Cmd::Mon(i)))).collect(),
        delay: DELAYS.iter().map(|(d, l)| (*d, ck(&mut cmds, tr(l), false, Cmd::Delay(*d)))).collect(),
        every: EVERY.iter().map(|(i, l)| (*i, ck(&mut cmds, l, false, Cmd::Every(*i)))).collect(),
        style: vec![(false, ck(&mut cmds, tr("Moderne"), false, Cmd::Native(false))), (true, ck(&mut cmds, tr("Système"), false, Cmd::Native(true)))],
        autostart: ck(&mut cmds, tr("Lancer avec Windows"), false, Cmd::TogAutostart),
        admin: ck(&mut cmds, tr("Démarrer en tant qu'administrateur"), false, Cmd::TogAdmin),
        setdir: mi(&mut cmds, "", Cmd::SetDir),
        keys: (0..HOTKEYS).map(|i| mi(&mut cmds, "", Cmd::Hotkey(i))).collect(),
        lang: LANGUAGES.iter().enumerate().map(|(i, (code, _, _))| (*code, ck(&mut cmds, "", false, Cmd::Lang(i)))).collect(),
        s_lang: Submenu::new("", true),
        s_fmt: Submenu::new("", true),
        s_res: Submenu::new("", true),
        s_mon: Submenu::new("", true),
        s_delay: Submenu::new("", true),
        s_every: Submenu::new("", true),
        s_folders: Submenu::new("", true),
        s_style: Submenu::new("", true),
    };
    let mut today = today_count(&cfg);
    let mut last_shot = last_capture(&cfg);
    let mut tip_at = Instant::now() + Duration::from_secs(30);
    sync(&it, &cfg, today);

    let capture = Submenu::new(tr("Capturer"), true);
    capture
        .append_items(&[
            &it.snap,
            &it.zone,
            &it.zoneclip,
            &it.zonetext,
            &it.zonegif,
            &it.lastzone,
            &PredefinedMenuItem::separator(),
            &it.d_screen,
            &it.d_window,
            &PredefinedMenuItem::separator(),
            &it.pick,
        ])
        .unwrap();

    let v_settings = mi(&mut cmds, tr("Paramètres vidéo…"), Cmd::SettingsVideo);
    it.s_video.append_items(&[&it.v_clip, &it.v_rec, &PredefinedMenuItem::separator(), &it.v_buffer, &v_settings]).unwrap();

    let r_open = mi(&mut cmds, tr("Ouvrir"), Cmd::Last);
    let r_copy = mi(&mut cmds, tr("Copier dans le presse-papiers"), Cmd::CopyLast);
    let recent = Submenu::new(tr("Dernière capture"), true);
    let r_pin = mi(&mut cmds, tr("Épingler à l'écran"), Cmd::PinLast);
    let r_trash = mi(&mut cmds, tr("Mettre à la corbeille"), Cmd::TrashLast);
    recent.append_items(&[&r_open, &r_copy, &r_pin, &PredefinedMenuItem::separator(), &r_trash]).unwrap();

    let f_caps = mi(&mut cmds, tr("Dossier des captures"), Cmd::Folder);
    let f_conf = mi(&mut cmds, tr("Dossier de configuration"), Cmd::ConfigDir);
    let f_logs = mi(&mut cmds, tr("Dossier des journaux"), Cmd::LogsDir);
    let dirs = Submenu::new(tr("Dossiers"), true);
    dirs.append_items(&[&f_caps, &f_conf, &f_logs]).unwrap();

    // réglages : choix en sous-menus (le titre montre la valeur en cours), puis les interrupteurs
    for (_, c) in &it.fmt {
        it.s_fmt.append(c).unwrap();
    }
    for (_, c) in &it.res {
        it.s_res.append(c).unwrap();
    }
    for (_, c) in &it.mon {
        it.s_mon.append(c).unwrap();
    }
    for (_, c) in &it.delay {
        it.s_delay.append(c).unwrap();
    }
    for (_, c) in &it.every {
        it.s_every.append(c).unwrap();
    }
    for (_, c) in &it.folders {
        it.s_folders.append(c).unwrap();
    }
    for (_, c) in &it.style {
        it.s_style.append(c).unwrap();
    }
    for (_, c) in &it.lang {
        it.s_lang.append(c).unwrap();
    }
    let quick = Submenu::new(tr("Réglages"), true);
    quick
        .append_items(&[
            &it.s_fmt,
            &it.s_res,
            &it.s_mon,
            &it.s_delay,
            &it.s_every,
            &it.s_folders,
            &it.loupe,
            &PredefinedMenuItem::separator(),
            &it.clip,
            &it.sound,
            &it.flash,
            &it.preview,
            &PredefinedMenuItem::separator(),
            &it.v_on,
            &it.v_mic,
            &it.v_preview,
            &it.v_notify,
            &PredefinedMenuItem::separator(),
            &it.setdir,
            &it.autostart,
            &it.admin,
            &it.s_lang,
            &it.s_style,
        ])
        .unwrap();

    let shortcuts = Submenu::new(tr("Raccourcis"), true);
    for m in &it.keys {
        shortcuts.append(m).unwrap();
    }
    let settings = mi(&mut cmds, tr("Paramètres…"), Cmd::Settings);
    let quit = mi(&mut cmds, tr("Quitter"), Cmd::Quit);
    // textes fixes du menu natif, remis à jour quand la langue change
    let mut statics: Vec<(Lbl, &'static str)> = vec![
        (Lbl::C(it.auto.clone()), "Capture automatique (timelapse)"),
        (Lbl::C(it.pause.clone()), "Suspendre les raccourcis"),
        (Lbl::C(it.clip.clone()), "Copier dans le presse-papiers"),
        (Lbl::C(it.sound.clone()), "Bip sonore"),
        (Lbl::C(it.flash.clone()), "Clignotement de l'icône"),
        (Lbl::C(it.preview.clone()), "Aperçu flottant"),
        (Lbl::C(it.loupe.clone()), "Loupe pendant la sélection"),
        (Lbl::S(capture.clone()), "Capturer"),
        (Lbl::M(r_open.clone()), "Ouvrir"),
        (Lbl::M(r_copy.clone()), "Copier dans le presse-papiers"),
        (Lbl::S(recent.clone()), "Dernière capture"),
        (Lbl::M(r_pin.clone()), "Épingler à l'écran"),
        (Lbl::M(r_trash.clone()), "Mettre à la corbeille"),
        (Lbl::M(f_caps.clone()), "Dossier des captures"),
        (Lbl::M(f_conf.clone()), "Dossier de configuration"),
        (Lbl::M(f_logs.clone()), "Dossier des journaux"),
        (Lbl::S(dirs.clone()), "Dossiers"),
        (Lbl::S(quick.clone()), "Réglages"),
        (Lbl::S(shortcuts.clone()), "Raccourcis"),
        (Lbl::C(it.autostart.clone()), "Lancer avec Windows"),
        (Lbl::C(it.admin.clone()), "Démarrer en tant qu'administrateur"),
        (Lbl::C(it.style[0].1.clone()), "Moderne"),
        (Lbl::C(it.style[1].1.clone()), "Système"),
        (Lbl::M(settings.clone()), "Paramètres…"),
        (Lbl::M(v_settings.clone()), "Paramètres vidéo…"),
        (Lbl::M(quit.clone()), "Quitter"),
    ];
    for (w, c) in &it.res {
        if let Some((_, label)) = RES.iter().find(|r| r.0 == *w) {
            statics.push((Lbl::C(c.clone()), *label));
        }
    }
    for ((_, c), (_, label)) in it.mon.iter().zip(MONS.iter()) {
        statics.push((Lbl::C(c.clone()), *label));
    }
    statics.push((Lbl::C(it.delay[0].1.clone()), DELAYS[0].1));
    for (m, c) in &it.folders {
        statics.push((Lbl::C(c.clone()), FOLDERS[*m as usize]));
    }
    let menu = Menu::new();
    menu.append_items(&[
        &it.header,
        &it.today,
        &PredefinedMenuItem::separator(),
        &capture,
        &it.s_video,
        &it.auto,
        &PredefinedMenuItem::separator(),
        &it.gallery,
        &recent,
        &dirs,
        &PredefinedMenuItem::separator(),
        &quick,
        &shortcuts,
        &it.pause,
        &settings,
        &PredefinedMenuItem::separator(),
        &quit,
    ])
    .unwrap();

    // Au démarrage de Windows, la barre des tâches n'est parfois pas encore prête : on réessaie (jusqu'à ~3 min)
    let mut built = None;
    for _ in 0..90 {
        let mut b = TrayIconBuilder::new()
            .with_menu_on_left_click(false)
            .with_icon(icon(cfg.accent_rgb(), video_dot(crate::vidcfg::State::default(), &cfg)))
            .with_tooltip(tooltip(&cfg, &keys, false, false, last_shot));
        if cfg.tray_menu == "native" {
            b = b.with_menu(Box::new(menu.clone())); // menu natif de Windows
        }
        let r = b.build();
        if let Ok(t) = r {
            built = Some(t);
            break;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    let Some(tray) = built else {
        log("could not create the tray icon (taskbar unavailable)");
        return;
    };
    log("tray icon created, daemon ready");
    let dir = cfg.save_dir.clone();
    std::thread::spawn(move || clean_work_files(&dir));

    let (tx, rx) = mpsc::channel::<bool>();
    let (dir_tx, dir_rx) = mpsc::channel::<String>(); // dossier choisi depuis le menu
    // démarrage en administrateur changé depuis le menu : (activé ?, résultat), une fois que Windows a
    // eu sa confirmation ; pas d'autre changement tant qu'elle est en attente
    let (admin_tx, admin_rx) = mpsc::channel::<(bool, Result<(), String>)>();
    let mut admin_busy = false;
    let mut paused = false;
    let mut auto_on = false;
    let mut auto_next: Option<Instant> = None;
    let mut gallery: Option<Child> = None;
    // redémarré en administrateur depuis la galerie : on la rouvre (sur Paramètres > Système si c'est
    // de là que venait la demande). Ou lancé à la main avec l'option qui ouvre la fenêtre : au milieu de l'écran
    let reopen = reopen_settings_path();
    if let Ok(t) = std::fs::metadata(&reopen).and_then(|m| m.modified()) {
        let what = std::fs::read_to_string(&reopen).unwrap_or_default();
        let _ = std::fs::remove_file(&reopen);
        if t.elapsed().map(|d| d.as_secs() < 30).unwrap_or(false) {
            if what.trim() == "launch" {
                log("launched by the user: opening the window too");
            }
            gallery = spawn_self(match what.trim() {
                "launch" => &["--gui", "--centered"],
                "gallery" => &["--gui"],
                _ => &["--gui", "--settings", "--system"],
            });
        }
    }
    let mut region: Option<Child> = None;
    let mut popup: Option<Child> = None;
    let mut keywin: Option<Child> = None; // fenêtre « Raccourci » ouverte depuis le menu (style moderne)
    // fenêtre « Raccourci » façon Windows (menu en style système), dans un fil du démon
    let key_dlg = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mut native_menu = cfg.tray_menu == "native";
    let mut pending: Option<(Instant, Mode)> = None;
    let mut pick_at: Option<Instant> = None;
    let mut flash_until: Option<Instant> = None;
    let mut next_cleanup = Instant::now();
    // vidéo : l'enregistreur (processus à part) n'existe que pendant le replay ou un enregistrement
    let mut video = crate::vidctl::VideoCtl::default();
    let mut vstate = crate::vidcfg::State::default();
    crate::vidcfg::set_state(vstate); // rien en cours au démarrage
    let mut vdot = video_dot(vstate, &cfg);
    // « Quitter » ou redémarrage en administrateur : plus rien ne doit repartir (l'enregistreur vidéo
    // relancé au tour même où l'on s'arrête tournait encore quelques secondes, à côté du nouveau)
    let mut leaving = false;

    event_loop.run(move |_, _, flow| {
        if leaving {
            *flow = ControlFlow::Exit;
            return;
        }
        let now = Instant::now();
        // le démon dort entre deux réveils (~10 par seconde) : CPU ≈ 0 %
        *flow = ControlFlow::WaitUntil(now + Duration::from_millis(100));

        // pendant qu'on change un raccourci, les raccourcis ne déclenchent rien
        let editing_keys = running(&mut keywin) || key_dlg.load(std::sync::atomic::Ordering::Relaxed);
        while let Ok(e) = GlobalHotKeyEvent::receiver().try_recv() {
            if paused || editing_keys || e.state() != HotKeyState::Pressed {
                continue;
            }
            match keys.iter().position(|k| k.map(|h| h.id()) == Some(e.id())) {
                Some(0) => trigger(&cfg, Mode::Screen, &tx, &mut pending),
                Some(1) => open_region(&cfg, &mut region, "--region"),
                Some(2) => trigger(&cfg, Mode::Window, &tx, &mut pending),
                Some(3) => trigger(&cfg, Mode::LastZone, &tx, &mut pending),
                Some(4) => open_gallery(&mut gallery, false),
                Some(5) => open_region(&cfg, &mut region, "--region-clip"),
                Some(7) => open_region(&cfg, &mut region, "--region-text"),
                Some(8) => zone_gif(&cfg, &mut region),
                Some(9) => video_clip(&mut video, &cfg),
                Some(10) => ask_rec(&mut video, &cfg),
                // pipette : la couleur est copiée par `do_pick`, l'icône clignote en vert si elle a marché
                Some(6) if do_pick(&it) && cfg.flash => {
                    let _ = tray.set_icon(Some(icon(GREEN, vdot)));
                    flash_until = Some(now + Duration::from_millis(600));
                }
                _ => {}
            }
        }
        while let Ok(e) = TrayIconEvent::receiver().try_recv() {
            // la souris arrive sur l'icône : avant que l'infobulle ou le menu s'affiche, on compte aussi ce que
            // d'autres programmes de Shirokap ont enregistré (zone, GIF, vidéo, clip)
            if matches!(e, TrayIconEvent::Enter { .. }) {
                let n = today_count(&cfg);
                if n != today {
                    today = n;
                    it.today.set_text(today_label(today));
                }
                last_shot = last_capture(&cfg);
                let _ = tray.set_tooltip(Some(tooltip(&cfg, &keys, paused, auto_on, last_shot)));
                // menu système : « Démarrer en tant qu'administrateur » (l'exe a pu être déplacé depuis)
                if cfg.tray_menu == "native" {
                    sync_admin(&it);
                }
            }
            if let TrayIconEvent::Click { button, button_state: MouseButtonState::Up, position, .. } = e {
                match button {
                    MouseButton::Left => open_gallery(&mut gallery, false),
                    MouseButton::Right => {
                        if cfg.tray_menu != "native" {
                            open_popup(&mut popup, position.x as i32, position.y as i32, paused, auto_on);
                        }
                    }
                    MouseButton::Middle => {
                        if !paused {
                            trigger(&cfg, Mode::Screen, &tx, &mut pending); // clic molette = capture
                        }
                    }
                }
            }
        }
        let mut todo: Vec<Cmd> = Vec::new();
        while let Ok(e) = MenuEvent::receiver().try_recv() {
            if let Some(c) = cmds.get(&e.id).cloned() {
                todo.push(c);
            }
        }
        // commandes du menu moderne : il les dépose une par une dans un fichier, même quand il reste
        // ouvert (réglages) ; il attend qu'on ait pris la précédente avant d'écrire la suivante
        if popup.as_mut().map(|c| matches!(c.try_wait(), Ok(Some(_)))).unwrap_or(false) {
            popup = None;
        }
        if let Ok(t) = std::fs::read_to_string(popup_cmd_path()) {
            let _ = std::fs::remove_file(popup_cmd_path());
            if let Some(c) = parse_cmd(&t) {
                todo.push(c);
            }
        }
        // démarrage en administrateur : confirmation de Windows obtenue (ou refusée)
        while let Ok((on, r)) = admin_rx.try_recv() {
            admin_busy = false;
            match r {
                Ok(()) => {
                    log(if on { "administrator start turned on" } else { "administrator start turned off" });
                    // activé depuis le menu : on passe tout de suite en administrateur
                    if on && !is_elevated() {
                        todo.push(Cmd::RestartAdmin(false));
                    }
                }
                Err(e) => log(&format!("administrator start: {e}")),
            }
            sync(&it, &cfg, today);
        }
        for cmd in todo {
            match cmd {
                Cmd::Gallery => open_gallery(&mut gallery, false),
                Cmd::Settings => open_gallery(&mut gallery, true),
                Cmd::SettingsSystem => {
                    // galerie déjà ouverte : elle passe sur Paramètres > Système ; sinon elle s'ouvre dessus
                    if running(&mut gallery) {
                        write_shared(&gallery_cmd_path(), "settings:system");
                        focus_gallery();
                    } else {
                        gallery = spawn_self(&["--gui", "--settings", "--system"]);
                    }
                }
                Cmd::Snap(m) => {
                    std::thread::sleep(Duration::from_millis(400)); // laisse le menu se fermer
                    shoot(&cfg, m, &tx, false);
                }
                Cmd::Delayed(m) => pending = Some((now + Duration::from_secs(delayed_secs(&cfg) as u64), m)),
                Cmd::Zone => open_region(&cfg, &mut region, "--region"),
                Cmd::ZoneClip => open_region(&cfg, &mut region, "--region-clip"),
                Cmd::ZoneText => open_region(&cfg, &mut region, "--region-text"),
                Cmd::ZoneGif => zone_gif(&cfg, &mut region),
                Cmd::Clip => video_clip(&mut video, &cfg),
                Cmd::Record => {
                    std::thread::sleep(Duration::from_millis(300)); // laisse le menu se fermer
                    ask_rec(&mut video, &cfg);
                }
                Cmd::VideoRetry => video.retry(),
                Cmd::TogBuffer => {
                    cfg.video_buffer = !cfg.video_buffer;
                    persist(&cfg, &mut mtime);
                    sync(&it, &cfg, today);
                }
                Cmd::TogVideo => {
                    if crate::obsrt::installed() {
                        // les raccourcis vidéo sont pris ou libérés, l'enregistreur démarre ou s'arrête
                        cfg.video = !cfg.video;
                        persist(&cfg, &mut mtime);
                        if !paused {
                            rebind(&mgr, &mut keys, &cfg);
                        }
                    } else if running(&mut gallery) {
                        // moteur pas encore installé : la page qui l'installe
                        write_shared(&gallery_cmd_path(), "settings:video");
                        focus_gallery();
                    } else {
                        gallery = spawn_self(&["--gui", "--settings", "--video"]);
                    }
                    sync(&it, &cfg, today); // la case du menu classique suit (décochée tant que rien n'est installé)
                }
                Cmd::SettingsVideo => {
                    if running(&mut gallery) {
                        write_shared(&gallery_cmd_path(), "settings:video");
                        focus_gallery();
                    } else {
                        gallery = spawn_self(&["--gui", "--settings", "--video"]);
                    }
                }
                Cmd::Edit(p) => open_editor(&mut gallery, &p),
                Cmd::Pick => pick_at = Some(now + Duration::from_secs(3)),
                Cmd::PinLast => {
                    // une vidéo ne s'épingle pas : la dernière image ou le dernier GIF
                    if let Some(i) = list_items(&cfg.save_dir).iter().find(|i| !is_video(&i.path)) {
                        let s = i.path.display().to_string();
                        let _ = spawn_self(&["--pin", s.as_str()]);
                    }
                }
                Cmd::TrashLast => {
                    if let Some(i) = list_items(&cfg.save_dir).first() {
                        if trash::delete(&i.path).is_ok() {
                            let _ = std::fs::remove_file(thumb_path(&i.path));
                        }
                    }
                    today = today_count(&cfg);
                    last_shot = last_capture(&cfg);
                    sync(&it, &cfg, today);
                }
                Cmd::Auto => {
                    auto_on = !auto_on;
                    it.auto.set_checked(auto_on);
                    auto_next = if auto_on { Some(now + Duration::from_secs(cfg.interval_secs.max(1) as u64)) } else { None };
                    let _ = tray.set_tooltip(Some(tooltip(&cfg, &keys, paused, auto_on, last_shot)));
                }
                Cmd::Last => {
                    if let Some(i) = list_items(&cfg.save_dir).first() {
                        let _ = Command::new("explorer").arg(&i.path).spawn();
                    }
                }
                Cmd::CopyLast => copy_last(&cfg),
                Cmd::Folder => {
                    let _ = Command::new("explorer").arg(&cfg.save_dir).spawn();
                }
                Cmd::ConfigDir => {
                    if let Some(d) = config_path().parent() {
                        let _ = Command::new("explorer").arg(d).spawn();
                    }
                }
                Cmd::LogsDir => {
                    let _ = std::fs::create_dir_all(log_dir());
                    let _ = Command::new("explorer").arg(log_dir()).spawn();
                }
                Cmd::Pause => {
                    paused = !paused;
                    // suspendus : tous les raccourcis sont libérés (les touches reviennent aux autres
                    // programmes, un jeu par exemple), puis repris tels que réglés
                    if paused {
                        release_keys(&mgr, &mut keys);
                    } else {
                        rebind(&mgr, &mut keys, &cfg);
                    }
                    log(if paused { "shortcuts paused" } else { "shortcuts resumed" });
                    it.pause.set_checked(paused);
                    let _ = tray.set_icon(Some(icon(if paused { GRAY } else { cfg.accent_rgb() }, vdot)));
                    let _ = tray.set_tooltip(Some(tooltip(&cfg, &keys, paused, auto_on, last_shot)));
                }
                Cmd::Quit => {
                    video.shutdown(); // un enregistrement en cours est gardé
                    crate::vidcfg::set_state(Default::default());
                    close_app_windows(&mut [&mut gallery, &mut region, &mut popup, &mut keywin]);
                    wait_for_captures();
                    log("quit from the tray menu");
                    leaving = true;
                    break;
                }
                Cmd::TogAutostart if !admin_busy => {
                    // le désactiver peut retirer la tâche « en administrateur » : Windows demande alors
                    // une confirmation, qu'on attend hors du fil du tray
                    let on = !autostart_enabled();
                    it.autostart.set_checked(on);
                    if !on && admin_task_exists() {
                        it.admin.set_checked(false);
                        admin_busy = true;
                        let tx = admin_tx.clone();
                        std::thread::spawn(move || {
                            set_autostart(false);
                            let _ = tx.send((false, if admin_task_exists() { Err("cancelled".into()) } else { Ok(()) }));
                        });
                    } else {
                        set_autostart(on);
                    }
                }
                c @ (Cmd::TogAdmin | Cmd::AdminUpdate) if !admin_busy => {
                    // décoché aussi quand la tâche lance un autre exe : l'activer la met à jour pour celui-ci
                    let on = c == Cmd::AdminUpdate || !admin_start_state().0;
                    it.admin.set_checked(on);
                    admin_busy = true;
                    let tx = admin_tx.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send((on, set_admin_start(on)));
                    });
                }
                Cmd::TogAutostart | Cmd::TogAdmin | Cmd::AdminUpdate => sync(&it, &cfg, today), // confirmation déjà en attente
                Cmd::RestartAdmin(plain) => {
                    video.shutdown();
                    crate::vidcfg::set_state(Default::default());
                    let reopen = running(&mut gallery);
                    close_app_windows(&mut [&mut gallery, &mut region, &mut popup, &mut keywin]);
                    if reopen {
                        // le nouveau Shirokap rouvre la galerie, ou les paramètres (page Système) d'où on venait
                        let _ = std::fs::write(reopen_settings_path(), if plain { "gallery" } else { "system" });
                    }
                    // raccourcis libérés : le nouveau Shirokap doit pouvoir les prendre
                    release_keys(&mgr, &mut keys);
                    wait_for_captures();
                    if hand_over_elevated(&mut lock) {
                        log("restarted as administrator");
                        leaving = true;
                        break;
                    } else {
                        log("the administrator task did not start");
                        let _ = std::fs::remove_file(reopen_settings_path());
                        if !paused {
                            rebind(&mgr, &mut keys, &cfg);
                        }
                        if reopen {
                            open_gallery(&mut gallery, true);
                        }
                    }
                }
                Cmd::Hotkey(i) => {
                    use std::sync::atomic::Ordering;
                    if running(&mut keywin) || key_dlg.load(Ordering::Relaxed) {
                        // déjà ouverte
                    } else if cfg.tray_menu == "native" {
                        // style système : simple fenêtre Windows dans un fil, sans moteur graphique
                        allow_foreground();
                        let flag = key_dlg.clone();
                        flag.store(true, Ordering::Relaxed);
                        std::thread::spawn(move || {
                            crate::keydlg::run(i);
                            flag.store(false, Ordering::Relaxed);
                        });
                    } else {
                        keywin = spawn_self(&["--hotkey", &i.to_string()]);
                    }
                }
                Cmd::SetDir => {
                    // le choix du dossier ouvre une fenêtre : dans un fil à part, pour que les raccourcis
                    // continuent de marcher pendant qu'elle est ouverte
                    let tx = dir_tx.clone();
                    let start = cfg.save_dir.clone();
                    std::thread::spawn(move || {
                        if let Some(p) = rfd::FileDialog::new().set_title(tr("Dossier des captures")).set_directory(&start).pick_folder() {
                            let _ = tx.send(p.display().to_string());
                        }
                    });
                }
                Cmd::TogClip
                | Cmd::TogSound
                | Cmd::TogFlash
                | Cmd::TogPreview
                | Cmd::TogVPreview
                | Cmd::TogVNotify
                | Cmd::TogMic
                | Cmd::Folders(_)
                | Cmd::TogLoupe
                | Cmd::Res(_)
                | Cmd::Fmt(_)
                | Cmd::Mon(_)
                | Cmd::Delay(_)
                | Cmd::Every(_)
                | Cmd::Lang(_)
                | Cmd::Native(_) => {
                    match cmd {
                        Cmd::TogClip => cfg.clipboard = !cfg.clipboard,
                        Cmd::TogSound => cfg.sound = !cfg.sound,
                        Cmd::TogFlash => cfg.flash = !cfg.flash,
                        Cmd::TogPreview => cfg.preview = !cfg.preview,
                        Cmd::TogVPreview => cfg.video_preview = !cfg.video_preview,
                        Cmd::TogVNotify => cfg.video_notify = !cfg.video_notify,
                        Cmd::TogMic => cfg.video_mic = !cfg.video_mic,
                        Cmd::Folders(m) => {
                            cfg.folder_per_window = m == 1;
                            cfg.folder_per_month = m == 2;
                        }
                        Cmd::TogLoupe => cfg.loupe = !cfg.loupe,
                        Cmd::Res(w) => cfg.target_width = w,
                        Cmd::Fmt(jpg) => cfg.format = if jpg { "jpg" } else { "png" }.into(),
                        Cmd::Mon(i) => cfg.monitor_mode = MONS[i].0.into(),
                        Cmd::Delay(d) => cfg.delay_secs = d,
                        Cmd::Every(i) => {
                            cfg.interval_secs = i;
                            if auto_on {
                                auto_next = Some(now + Duration::from_secs(i.max(1) as u64));
                            }
                        }
                        Cmd::Lang(i) => {
                            cfg.language = LANGUAGES[i].0.into();
                            set_lang(&cfg.language);
                            relabel(&statics);
                            let _ = tray.set_tooltip(Some(tooltip(&cfg, &keys, paused, auto_on, last_shot)));
                        }
                        Cmd::Native(n) => {
                            cfg.tray_menu = if n { "native" } else { "modern" }.into();
                            // le nouveau style s'applique tout de suite au prochain clic droit
                            native_menu = n;
                            let m: Option<Box<dyn ContextMenu>> = if n { Some(Box::new(menu.clone())) } else { None };
                            tray.set_menu(m);
                        }
                        _ => {}
                    }
                    persist(&cfg, &mut mtime);
                    sync(&it, &cfg, today);
                }
            }
        }

        if leaving {
            *flow = ControlFlow::Exit;
            return;
        }

        // nouveau dossier des captures choisi dans le menu
        while let Ok(d) = dir_rx.try_recv() {
            cfg.save_dir = d;
            persist(&cfg, &mut mtime);
            today = today_count(&cfg);
            last_shot = last_capture(&cfg);
            sync(&it, &cfg, today);
        }
        // minuteur (délai avant capture)
        if let Some((t, m)) = pending {
            if now >= t {
                pending = None;
                shoot(&cfg, m, &tx, false);
            }
        }
        // pipette différée (depuis le menu)
        if let Some(t) = pick_at {
            if now >= t {
                pick_at = None;
                if do_pick(&it) && cfg.flash {
                    let _ = tray.set_icon(Some(icon(GREEN, vdot)));
                    flash_until = Some(now + Duration::from_millis(600));
                }
            }
        }
        // timelapse
        if let Some(t) = auto_next {
            if auto_on && now >= t {
                auto_next = Some(now + Duration::from_secs(cfg.interval_secs.max(1) as u64));
                if !paused {
                    shoot(&auto_cfg(&cfg), Mode::Screen, &tx, true);
                }
            }
        }
        // capture terminée : compteur du menu + clignotement vert
        // (le reste du menu n'a pas changé : le relire demande à Windows l'état du démarrage automatique, et les
        // appuis suivants attendaient pendant ce temps)
        while let Ok(flash) = rx.try_recv() {
            today = today_count(&cfg);
            last_shot = last_capture(&cfg);
            it.today.set_text(today_label(today));
            let _ = tray.set_tooltip(Some(tooltip(&cfg, &keys, paused, auto_on, last_shot)));
            if flash && cfg.flash && !paused {
                let _ = tray.set_icon(Some(icon(GREEN, vdot)));
                flash_until = Some(now + Duration::from_millis(600));
            }
        }
        if let Some(t) = flash_until {
            if now >= t {
                flash_until = None;
                let _ = tray.set_icon(Some(icon(if paused { GRAY } else { cfg.accent_rgb() }, vdot)));
            }
        }
        // vidéo : ce que l'enregistreur annonce, puis l'état (menu, infobulle, pastille de l'icône)
        if video.count_over() {
            toggle_rec(&mut video, &cfg);
        }
        for ev in video.tick(&cfg) {
            if video_event(ev, &cfg) && cfg.flash && !paused {
                let _ = tray.set_icon(Some(icon(GREEN, vdot)));
                flash_until = Some(now + Duration::from_millis(600));
            }
        }
        let st = video.state();
        if st != vstate {
            vstate = st;
            crate::vidcfg::set_state(st);
            sync(&it, &cfg, today);
            let _ = tray.set_tooltip(Some(tooltip(&cfg, &keys, paused, auto_on, last_shot)));
            vdot = video_dot(st, &cfg);
            if flash_until.is_none() {
                let _ = tray.set_icon(Some(icon(if paused { GRAY } else { cfg.accent_rgb() }, vdot)));
            }
        }
        // l'infobulle dit « il y a 5 min » : remise à jour de temps en temps
        if now >= tip_at {
            tip_at = now + Duration::from_secs(30);
            let _ = tray.set_tooltip(Some(tooltip(&cfg, &keys, paused, auto_on, last_shot)));
        }
        // nettoyage automatique des vieilles captures (si activé), toutes les 6 h
        if now >= next_cleanup {
            next_cleanup = now + Duration::from_secs(6 * 3600);
            let c = cfg.clone();
            std::thread::spawn(move || cleanup_old(&c));
        }
        // rechargement à chaud de la config
        let m = config_mtime();
        if m != mtime {
            mtime = m;
            cfg = Config::load();
            if !paused {
                rebind(&mgr, &mut keys, &cfg);
            }
            set_lang(&cfg.language);
            relabel(&statics);
            let now_native = cfg.tray_menu == "native";
            if now_native != native_menu {
                native_menu = now_native;
                let m: Option<Box<dyn ContextMenu>> = if now_native { Some(Box::new(menu.clone())) } else { None };
                tray.set_menu(m);
            }
            today = today_count(&cfg);
            last_shot = last_capture(&cfg);
            sync(&it, &cfg, today);
            vdot = video_dot(vstate, &cfg); // vidéo activée ou coupée : l'anneau suit
            let _ = tray.set_icon(Some(icon(if paused { GRAY } else { cfg.accent_rgb() }, vdot)));
            let _ = tray.set_tooltip(Some(tooltip(&cfg, &keys, paused, auto_on, last_shot)));
        }
    });
}

use image::{
    codecs::{
        jpeg::JpegEncoder,
        png::{CompressionType, FilterType as PngFilter, PngEncoder},
    },
    imageops::FilterType,
    ExtendedColorType, ImageEncoder, RgbaImage,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{hash_map::DefaultHasher, HashSet},
    fs,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    process::{Child, Command},
    time::SystemTime,
};
use windows_sys::Win32::{
    Foundation::POINT,
    Media::Audio::{PlaySoundW, SND_MEMORY},
    UI::{
        HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
        WindowsAndMessaging::GetCursorPos,
    },
};

static BEEP: &[u8] = include_bytes!("../assets/beep.wav");

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    pub hotkey: String,         // capture d'écran
    pub hotkey_region: String,  // capture de zone
    pub hotkey_window: String,  // capture de la fenêtre active
    pub hotkey_last_region: String, // refaire la dernière zone
    pub hotkey_gallery: String, // ouvrir la galerie
    pub hotkey_region_clip: String, // zone vers le presse-papiers (sans fichier)
    pub hotkey_picker: String,  // pipette : copie la couleur sous le curseur
    pub hotkey_ocr: String,     // zone → texte : lit le texte d'une zone (OCR) et le copie
    pub interval_secs: u32,     // intervalle du timelapse
    pub blocklist: String,      // fenêtres à ne jamais capturer (mots séparés par des virgules)
    pub cleanup_days: u32,      // 0 = jamais ; sinon corbeille des captures plus vieilles (favoris épargnés)
    pub editor: String,         // éditeur externe (vide = Paint)
    pub monitor_mode: String,   // "primary" | "cursor" | "all"
    pub target_width: u32,      // 0 = résolution native, sinon largeur de sortie (3840 = 4K)
    pub delay_secs: u32,
    pub save_dir: String,
    pub name_template: String,  // {window} {app} {date} {time} {year} {month} {day} {res} {n}
    pub format: String,         // "png" | "jpg"
    pub jpg_quality: u8,
    pub png_level: u8,          // 0 rapide, 1 normal, 2 maximal
    pub folder_per_window: bool,
    pub folder_per_month: bool, // un sous-dossier par mois (« 2026-12 ») ; ignoré si « par fenêtre » est activé
    pub clipboard: bool,
    pub sound: bool,
    pub flash: bool,
    pub preview: bool,          // aperçu flottant après une capture (Copier, Annoter, Épingler, Supprimer)
    pub loupe: bool,            // loupe au pixel près pendant la sélection d'une zone
    pub theme: String,          // "dark" | "light"
    pub accent: [u8; 3],        // couleur d'accent fixe (utilisée quand accent_auto est faux)
    #[serde(default)]           // ancienne config sans ce réglage : on garde la couleur fixe choisie
    pub accent_auto: bool,      // vrai : l'accent suit le thème (couleur propre à chaque thème)
    pub tray_menu: String,      // "modern" (menu dessiné par l'appli) | "native" (menu Windows)
    pub language: String,       // "auto" (langue de Windows) | "fr" | "en" | "es" | "de" | "zh"
    pub slide_secs: u32,        // durée d'affichage de chaque image du diaporama (secondes)
}

/// Mode « efficacité » complet, celui du gestionnaire des tâches (la feuille verte) : économie d'énergie
/// (`set_efficiency`) et priorité basse. Pour les fenêtres qui ne font qu'afficher quand on ne s'en sert
/// pas (capture épinglée, galerie en arrière-plan) ; `false` rend la pleine vitesse quand on y revient.
/// Pas pour le processus du tray : en priorité basse, il pourrait réagir en retard aux raccourcis quand
/// un jeu occupe tout le processeur.
pub fn set_background_mode(on: bool) {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetPriorityClass, IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS};
    set_efficiency(on);
    unsafe {
        SetPriorityClass(GetCurrentProcess(), if on { IDLE_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS });
    }
}

/// Mode économie d'énergie de Windows 11 (« EcoQoS ») : quand il est actif, Windows fait tourner le
/// processus sur des cœurs moins rapides et plus économes. La feuille « Mode efficacité » du gestionnaire
/// des tâches n'apparaît pas : elle demande en plus une priorité basse (voir `set_background_mode`),
/// qu'on évite pour le tray afin qu'il réagisse tout de suite aux raccourcis même quand un jeu occupe
/// le processeur.
/// Idéal pour ce qui travaille en arrière-plan ; sans effet (et sans erreur) sur les anciennes versions de Windows.
/// Rend au système la mémoire utilisée pendant une capture (image, encodage, carte graphique) :
/// le programme de fond redescend à sa taille de repos au lieu de garder ce pic.
pub fn trim_memory() {
    use windows_sys::Win32::System::{ProcessStatus::K32EmptyWorkingSet, Threading::GetCurrentProcess};
    unsafe { K32EmptyWorkingSet(GetCurrentProcess()) };
}

pub fn set_efficiency(on: bool) {
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, ProcessPowerThrottling, SetProcessInformation, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE,
    };
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: if on { PROCESS_POWER_THROTTLING_EXECUTION_SPEED } else { 0 },
    };
    unsafe {
        SetProcessInformation(
            GetCurrentProcess(),
            ProcessPowerThrottling,
            &state as *const _ as *const std::ffi::c_void,
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        );
    }
}

/// Couleur d'accent propre à chaque thème (mode « Auto »).
pub fn theme_accent(theme: &str) -> [u8; 3] {
    match theme {
        "shirokap" => [255, 255, 255], // blanc, comme le losange du logo
        "graphite" => [20, 184, 166],
        "midnight" => [99, 132, 255],
        "oled" => [34, 211, 238],
        "ocean" => [45, 212, 191],
        "forest" => [74, 222, 128],
        "dusk" => [192, 132, 252],
        "ruby" => [244, 63, 94],
        "glacier" => [125, 196, 228],
        "mocha" => [217, 160, 102],
        "neon" => [217, 70, 239],
        "light" => [37, 99, 235],
        "sand" => [194, 120, 62],
        "mint" => [16, 163, 127],
        "lavender" => [124, 58, 237],
        "sakura" => [219, 39, 119],
        "sky" => [2, 132, 199],
        _ => [59, 130, 246], // sombre
    }
}

impl Config {
    /// Couleur d'accent réellement affichée : celle du thème en mode « Auto », sinon la couleur fixe.
    pub fn accent_rgb(&self) -> [u8; 3] {
        if self.accent_auto {
            theme_accent(&self.theme)
        } else {
            self.accent
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        let dir = directories::UserDirs::new()
            .and_then(|d| d.picture_dir().map(|p| p.join("Shirokap")))
            .unwrap_or_else(|| PathBuf::from("Shirokap"));
        Self {
            hotkey: "F12".into(),
            hotkey_region: "Shift+F12".into(),
            hotkey_window: "Alt+F12".into(),
            hotkey_last_region: "Ctrl+F12".into(),
            hotkey_gallery: "Ctrl+Shift+F12".into(),
            hotkey_region_clip: "Shift+F11".into(),
            hotkey_picker: "Alt+F11".into(),
            hotkey_ocr: "Ctrl+F11".into(),
            interval_secs: 30,
            blocklist: String::new(),
            cleanup_days: 0,
            editor: "mspaint".into(),
            monitor_mode: "primary".into(),
            target_width: 0,
            delay_secs: 0,
            save_dir: dir.to_string_lossy().into(),
            name_template: "{date}_{time}".into(),
            format: "png".into(),
            jpg_quality: 90,
            png_level: 0,
            folder_per_window: false,
            folder_per_month: false,
            clipboard: false, // à activer dans les paramètres si on le souhaite
            sound: false,
            flash: true,
            preview: false, // désactivé par défaut : l'appli reste discrète
            loupe: true,
            theme: if windows_light_mode() { "light" } else { "dark" }.into(), // comme Windows
            accent: [59, 130, 246],
            accent_auto: true,
            tray_menu: "modern".into(),
            language: "auto".into(),
            slide_secs: 3,
        }
    }
}

fn proj() -> directories::ProjectDirs {
    directories::ProjectDirs::from("", "", "Shirokap").expect("dossier utilisateur introuvable")
}
pub fn config_path() -> PathBuf {
    proj().config_dir().join("config.toml")
}
/// Fichier où le menu moderne dépose la commande choisie (lue ensuite par le démon).
pub fn popup_cmd_path() -> PathBuf {
    proj().data_local_dir().join("popup_cmd.txt")
}
/// Raccourcis que le démon n'a pas pu enregistrer (déjà pris par un autre programme), un par ligne.
pub fn hotkeys_taken_path() -> PathBuf {
    proj().data_local_dir().join("hotkeys_taken.txt")
}

/// Les 8 raccourcis de la config, dans l'ordre des `Keys` du démon.
pub fn hotkey_names(c: &Config) -> [&String; 8] {
    [&c.hotkey, &c.hotkey_region, &c.hotkey_window, &c.hotkey_last_region, &c.hotkey_gallery, &c.hotkey_region_clip, &c.hotkey_picker, &c.hotkey_ocr]
}

struct TakenCache {
    at: Option<std::time::Instant>,
    taken: Vec<global_hotkey::hotkey::HotKey>,
    own: Vec<global_hotkey::hotkey::HotKey>,
    tested: std::collections::HashMap<u32, bool>,
    mgr: Option<global_hotkey::GlobalHotKeyManager>,
}

thread_local! {
    static TAKEN: std::cell::RefCell<TakenCache> =
        std::cell::RefCell::new(TakenCache { at: None, taken: Vec::new(), own: Vec::new(), tested: Default::default(), mgr: None });
}

/// Ce raccourci est-il déjà pris par un autre programme ? Vrai s'il fait partie de ceux que le démon
/// n'a pas pu enregistrer ; sinon, pour une combinaison qui n'est pas déjà à Shirokap, on essaie de
/// l'enregistrer un instant (résultat gardé en mémoire : on peut l'appeler à chaque image).
pub fn hotkey_taken_elsewhere(val: &str) -> bool {
    use global_hotkey::hotkey::HotKey;
    let Ok(h) = val.trim().parse::<HotKey>() else { return false };
    TAKEN.with(|c| {
        let Ok(mut c) = c.try_borrow_mut() else { return false };
        // relu au plus une fois par seconde : la liste du démon et les raccourcis enregistrés
        if c.at.is_none_or(|t| t.elapsed().as_secs() >= 1) {
            c.at = Some(std::time::Instant::now());
            c.taken = std::fs::read_to_string(hotkeys_taken_path())
                .unwrap_or_default()
                .lines()
                .filter_map(|l| l.trim().parse().ok())
                .collect();
            let cfg = Config::load();
            c.own = hotkey_names(&cfg).iter().filter_map(|s| s.parse().ok()).collect();
        }
        if c.taken.contains(&h) {
            return true;
        }
        if c.own.contains(&h) {
            return false; // déjà à Shirokap (le démon l'a enregistré)
        }
        if let Some(&t) = c.tested.get(&h.id()) {
            return t;
        }
        if c.mgr.is_none() {
            c.mgr = global_hotkey::GlobalHotKeyManager::new().ok();
        }
        let t = match &c.mgr {
            Some(m) => match m.register(h) {
                Ok(()) => {
                    let _ = m.unregister(h);
                    false
                }
                Err(global_hotkey::Error::AlreadyRegistered(_)) => true,
                Err(_) => false,
            },
            None => false,
        };
        c.tested.insert(h.id(), t);
        t
    })
}

/// Demande déposée pour la galerie déjà ouverte (« settings » : aller aux paramètres).
/// Numéro du processus de l'aperçu flottant affiché : un nouvel aperçu remplace l'ancien.
pub fn preview_pid_path() -> PathBuf {
    proj().data_local_dir().join("preview.pid")
}

pub fn gallery_cmd_path() -> PathBuf {
    proj().data_local_dir().join("gallery_cmd.txt")
}
pub fn config_mtime() -> Option<SystemTime> {
    fs::metadata(config_path()).and_then(|m| m.modified()).ok()
}
impl Config {
    pub fn load() -> Self {
        match fs::read_to_string(config_path()) {
            Ok(s) => match toml::from_str(&s) {
                Ok(c) => c,
                Err(e) => {
                    log(&format!("config.toml unreadable, default settings used: {e}"));
                    let _ = fs::copy(config_path(), config_path().with_extension("toml.bad")); // copie de secours
                    Config::default()
                }
            },
            Err(_) => Config::default(),
        }
    }
    pub fn save(&self) {
        let p = config_path();
        if let Some(d) = p.parent() {
            let _ = fs::create_dir_all(d);
        }
        if let Ok(s) = toml::to_string_pretty(self) {
            let _ = fs::write(p, s);
        }
    }
}

// ---------- système ----------
pub fn dpi_aware() {
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}
/// Autorise n'importe quel processus de Shirokap à passer sa fenêtre au premier plan. Windows ne le
/// permet qu'au programme qui a la main (celui où l'on vient de cliquer) : le menu du tray et le démon
/// le donnent avant d'ouvrir une fenêtre, sinon elle s'ouvrirait derrière les autres.
pub fn allow_foreground() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};
    unsafe {
        AllowSetForegroundWindow(ASFW_ANY);
    }
}

/// Montre l'aperçu flottant de la capture `path` (s'il est activé dans les réglages).
pub fn show_preview(cfg: &Config, path: &Path) {
    if cfg.preview {
        let s = path.display().to_string();
        let _ = spawn_self(&["--preview", s.as_str()]);
    }
}

/// Dépose une commande pour le démon (même fichier que le menu moderne du tray), en attendant au plus
/// une seconde qu'il ait pris la précédente. Écrite à côté puis renommée : jamais lue à moitié.
pub fn send_to_daemon(cmd: &str) -> bool {
    let path = popup_cmd_path();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(1);
    while path.exists() {
        if std::time::Instant::now() >= end {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, cmd).is_ok() && fs::rename(&tmp, &path).is_ok()
}

pub fn spawn_self(args: &[&str]) -> Option<Child> {
    allow_foreground();
    match Command::new(std::env::current_exe().ok()?).args(args).spawn() {
        Ok(c) => Some(c),
        Err(e) => {
            log(&format!("could not start ({args:?}): {e}"));
            None
        }
    }
}

// ---------- journal ----------
pub fn log_dir() -> PathBuf {
    proj().data_local_dir().join("logs")
}
pub fn log_path() -> PathBuf {
    log_dir().join("shirokap.log")
}

/// Le journal : son ancienne partie (gardée quand il dépasse 512 Ko), puis l'actuelle.
pub fn log_files() -> [PathBuf; 2] {
    [log_dir().join("shirokap.old.log"), log_path()]
}

/// Taille du journal (les deux parties).
pub fn log_size() -> u64 {
    log_files().iter().filter_map(|f| fs::metadata(f).ok()).map(|m| m.len()).sum()
}

/// Efface le journal (les deux parties). La sauvegarde, s'il y en a une, est gardée.
pub fn clear_log() {
    for f in log_files() {
        let _ = fs::remove_file(f);
    }
}

/// Range tout le journal dans une copie datée du même dossier (`shirokap-backup-<date>.log`), puis repart
/// d'un journal vide : pratique pour garder les lignes d'un bug précis. Une seule sauvegarde est gardée,
/// la précédente est remplacée. Renvoie le nom du fichier créé.
pub fn backup_log() -> Option<String> {
    let mut all = Vec::new();
    for f in log_files() {
        if let Ok(b) = fs::read(f) {
            all.extend_from_slice(&b);
        }
    }
    if all.is_empty() {
        return None;
    }
    let dir = log_dir();
    if let Ok(rd) = fs::read_dir(&dir) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with("shirokap-backup-") && n.ends_with(".log") {
                let _ = fs::remove_file(e.path());
            }
        }
    }
    let name = format!("shirokap-backup-{}.log", chrono::Local::now().format("%Y-%m-%d_%H-%M-%S"));
    fs::write(dir.join(&name), all).ok()?;
    clear_log();
    Some(name)
}

/// Ajoute une ligne au journal (%LOCALAPPDATA%\Shirokap\data\logs). Ne bloque jamais : toute erreur d'écriture est ignorée.
pub fn log(msg: &str) {
    use std::io::Write;
    let dir = log_dir();
    let _ = fs::create_dir_all(&dir);
    let path = log_path();
    if fs::metadata(&path).map(|m| m.len() > 512 * 1024).unwrap_or(false) {
        let _ = fs::rename(&path, dir.join("shirokap.old.log")); // rotation : on garde l'ancien journal
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&path) {
        let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        let _ = writeln!(f, "[{now}] [pid {}] {msg}", std::process::id());
    }
}

/// Un plantage (panic) est écrit dans le journal avant la fermeture de l'appli.
pub fn install_panic_hook(mode: &'static str) {
    std::panic::set_hook(Box::new(move |info| {
        log(&format!("CRASH ({mode}, v{}): {info}", env!("CARGO_PKG_VERSION")));
    }));
}
/// Capture l'écran qui contient le curseur. Renvoie aussi la position (x, y) de cet écran.
pub fn monitor_shot_at_cursor() -> Option<(RgbaImage, i32, i32)> {
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    let m = xcap::Monitor::from_point(p.x, p.y).ok()?;
    let (mx, my) = (m.x().ok()?, m.y().ok()?);
    Some((opaque(crate::capture::monitor(&m)?), mx, my))
}
pub fn opaque(mut img: RgbaImage) -> RgbaImage {
    for p in img.pixels_mut() {
        p.0[3] = 255;
    }
    img
}
pub fn clean(s: &str, max: usize) -> String {
    let t: String = s
        .chars()
        .map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c })
        .take(max)
        .collect();
    t.trim_matches(|c| c == ' ' || c == '.').to_string()
}
pub fn human(b: u64) -> String {
    let b = b as f64;
    let [ko, mo, go] = crate::i18n::size_units();
    let s = if b >= 1e9 {
        format!("{:.1} {go}", b / 1e9)
    } else if b >= 1e6 {
        format!("{:.1} {mo}", b / 1e6)
    } else {
        format!("{:.0} {ko}", b / 1e3)
    };
    // virgule décimale en français, espagnol et allemand (« 10,6 Mo »)
    if crate::i18n::decimal_comma() {
        s.replacen('.', ",", 1)
    } else {
        s
    }
}

// ---------- enregistrement ----------
fn rgb_bytes(img: &RgbaImage) -> Vec<u8> {
    let mut v = Vec::with_capacity(img.width() as usize * img.height() as usize * 3);
    for p in img.pixels() {
        v.extend_from_slice(&p.0[..3]);
    }
    v
}

/// Écrit un fichier d'un coup : d'abord sous un nom provisoire (`….part`, ignoré par la galerie),
/// puis renommé. La galerie ne voit jamais une image à moitié écrite (sinon sa miniature reste grise).
fn write_whole(path: &Path, write: impl FnOnce(std::io::BufWriter<fs::File>) -> Option<()>) -> Option<()> {
    let tmp = path.with_file_name(format!("{}.part", path.file_name()?.to_string_lossy()));
    let ok = write(std::io::BufWriter::new(fs::File::create(&tmp).ok()?)).and_then(|_| fs::rename(&tmp, path).ok());
    if ok.is_none() {
        let _ = fs::remove_file(&tmp);
    }
    ok
}

pub fn save_jpeg(img: &RgbaImage, path: &Path, quality: u8) -> Option<()> {
    if let Some(d) = path.parent() {
        fs::create_dir_all(d).ok()?;
    }
    write_whole(path, |f| {
        JpegEncoder::new_with_quality(f, quality)
            .write_image(&rgb_bytes(img), img.width(), img.height(), ExtendedColorType::Rgb8)
            .ok()
    })
}

pub fn save_png(img: &RgbaImage, path: &Path, level: u8) -> Option<()> {
    let c = match level {
        0 => CompressionType::Fast,
        1 => CompressionType::Default,
        _ => CompressionType::Best,
    };
    write_whole(path, |f| {
        PngEncoder::new_with_quality(f, c, PngFilter::Adaptive)
            .write_image(&rgb_bytes(img), img.width(), img.height(), ExtendedColorType::Rgb8)
            .ok()
    })
}

pub fn thumb_path(img: &Path) -> PathBuf {
    let mut h = DefaultHasher::new();
    img.hash(&mut h);
    proj().data_local_dir().join("thumbs").join(format!("{:x}.jpg", h.finish()))
}

pub fn make_thumb(img: &RgbaImage, dst: &Path) {
    let h = (480 * img.height() / img.width().max(1)).max(1);
    let t = image::imageops::thumbnail(img, 480, h);
    let _ = save_jpeg(&t, dst, 80);
}

pub fn copy_to_clipboard(img: &RgbaImage) {
    if let Ok(mut cb) = arboard::Clipboard::new() {
        let _ = cb.set_image(arboard::ImageData {
            width: img.width() as usize,
            height: img.height() as usize,
            bytes: std::borrow::Cow::Borrowed(img.as_raw().as_slice()),
        });
    }
}

/// Redimensionne (4K…), nomme, sauvegarde, crée la miniature, copie, bipe. Renvoie le chemin.
/// `title` : titre de la fenêtre active au moment de la capture ; `app` : nom de son programme (« chrome »).
pub fn finish(cfg: &Config, mut img: RgbaImage, title: &str, app: &str) -> Option<PathBuf> {
    if cfg.target_width > 0 && img.width() != cfg.target_width {
        let h = (img.height() as u64 * cfg.target_width as u64 / img.width().max(1) as u64).max(1) as u32;
        img = image::imageops::resize(&img, cfg.target_width, h, FilterType::Lanczos3);
    }
    let mut title = clean(title, 40);
    if title.is_empty() {
        title = "Bureau".into();
    }
    let now = chrono::Local::now();
    let mut dir = PathBuf::from(&cfg.save_dir);
    if cfg.folder_per_window {
        dir.push(&title);
    } else if cfg.folder_per_month {
        dir.push(now.format("%Y-%m").to_string());
    }
    let n_str = format!("{:04}", fs::read_dir(&dir).map(|d| d.flatten().count()).unwrap_or(0) + 1);
    let app = clean(app, 40);
    let app = if app.is_empty() { "app".to_string() } else { app };
    let name = clean(
        &cfg.name_template
            .replace("{window}", &title)
            .replace("{app}", &app)
            .replace("{date}", &now.format("%Y-%m-%d").to_string())
            .replace("{time}", &now.format("%Hh%Mm%Ss").to_string())
            .replace("{year}", &now.format("%Y").to_string())
            .replace("{month}", &now.format("%m").to_string())
            .replace("{day}", &now.format("%d").to_string())
            .replace("{res}", &format!("{}x{}", img.width(), img.height()))
            .replace("{n}", &n_str),
        120,
    );
    let name = if name.is_empty() { "capture".to_string() } else { name };

    fs::create_dir_all(&dir).ok()?;
    let jpg = cfg.format == "jpg";
    let ext = if jpg { "jpg" } else { "png" };
    let mut path = dir.join(format!("{name}.{ext}"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{name}_{n}.{ext}"));
        n += 1;
    }
    // la miniature d'abord : quand l'image apparaît dans la galerie, sa miniature est déjà prête
    make_thumb(&img, &thumb_path(&path));
    let ok = if jpg { save_jpeg(&img, &path, cfg.jpg_quality) } else { save_png(&img, &path, cfg.png_level) };
    if ok.is_none() {
        log(&format!("failed to write file: {}", path.display()));
        let _ = fs::remove_file(thumb_path(&path));
        return None;
    }
    if cfg.clipboard {
        copy_to_clipboard(&img);
    }
    if cfg.sound {
        // assets/beep.wav est intégré dans l'exe ; on est dans un thread, donc lecture synchrone
        unsafe { PlaySoundW(BEEP.as_ptr() as *const u16, std::ptr::null_mut(), SND_MEMORY) };
    }
    Some(path)
}

// ---------- favoris ----------
fn fav_path() -> PathBuf {
    proj().config_dir().join("favorites.txt")
}
pub fn load_favs() -> HashSet<PathBuf> {
    fs::read_to_string(fav_path())
        .map(|s| s.lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect())
        .unwrap_or_default()
}
pub fn save_favs(f: &HashSet<PathBuf>) {
    let txt: Vec<String> = f.iter().map(|p| p.display().to_string()).collect();
    if let Some(d) = fav_path().parent() {
        let _ = fs::create_dir_all(d);
    }
    let _ = fs::write(fav_path(), txt.join("\n"));
}

// ---------- liste des captures ----------
pub struct Item {
    pub path: PathBuf,
    pub folder: String,
    pub modified: SystemTime,
    pub size: u64,
}

fn scan(dir: &Path, folder: &str, out: &mut Vec<Item>) {
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("").to_lowercase();
            if matches!(ext.as_str(), "png" | "jpg" | "jpeg") {
                if let Ok(m) = e.metadata() {
                    if let Ok(t) = m.modified() {
                        out.push(Item { path: p, folder: folder.to_string(), modified: t, size: m.len() });
                    }
                }
            }
        }
    }
}

pub fn list_items(root: &str) -> Vec<Item> {
    let root = Path::new(root);
    let mut out = Vec::new();
    scan(root, "", &mut out);
    if let Ok(rd) = fs::read_dir(root) {
        for e in rd.flatten() {
            if e.path().is_dir() {
                scan(&e.path(), &e.file_name().to_string_lossy(), &mut out);
            }
        }
    }
    out.sort_by_key(|i| std::cmp::Reverse(i.modified));
    out
}

// ---------- lancement au démarrage (registre) ----------
/// Windows est-il réglé en mode clair pour les applications ? Le thème par défaut le suit
/// (« Clair » ou « Sombre ») ; en cas de doute, sombre.
pub fn windows_light_mode() -> bool {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let key: Vec<u16> = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize".encode_utf16().chain([0]).collect();
    let name: Vec<u16> = "AppsUseLightTheme".encode_utf16().chain([0]).collect();
    let (mut data, mut size) = (0u32, 4u32);
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), &mut data as *mut u32 as *mut _, &mut size)
    };
    r == 0 && data == 1
}

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

fn hidden(cmd: &mut Command) -> bool {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000).status().map(|s| s.success()).unwrap_or(false)
}
/// Délai des captures différées du menu (« Écran dans N s ») : celui des réglages, ou 5 s s'il est à 0.
pub fn delayed_secs(cfg: &Config) -> u32 {
    if cfg.delay_secs > 0 {
        cfg.delay_secs
    } else {
        5
    }
}

pub fn autostart_enabled() -> bool {
    hidden(Command::new("reg").args(["query", RUN_KEY, "/v", "Shirokap"]))
}
pub fn set_autostart(on: bool) {
    if on {
        // si l'entrée avait été désactivée dans le Gestionnaire des tâches, on la réactive
        hidden(Command::new("reg").args([
            "delete",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run",
            "/v",
            "Shirokap",
            "/f",
        ]));
        let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
        let val = format!("\"{exe}\"");
        hidden(Command::new("reg").args(["add", RUN_KEY, "/v", "Shirokap", "/t", "REG_SZ", "/d", val.as_str(), "/f"]));
    } else {
        hidden(Command::new("reg").args(["delete", RUN_KEY, "/v", "Shirokap", "/f"]));
    }
}

// ---------- dernière zone, blocklist, rangement, presse-papiers ----------
fn last_region_path() -> PathBuf {
    proj().config_dir().join("last_region.txt")
}
/// (x, y, largeur, hauteur) dans l'écran, puis position (mx, my) de cet écran.
pub fn save_last_region(x: u32, y: u32, w: u32, h: u32, mx: i32, my: i32) {
    if let Some(d) = last_region_path().parent() {
        let _ = fs::create_dir_all(d);
    }
    let _ = fs::write(last_region_path(), format!("{x} {y} {w} {h} {mx} {my}"));
}
pub fn load_last_region() -> Option<(u32, u32, u32, u32, i32, i32)> {
    let s = fs::read_to_string(last_region_path()).ok()?;
    let v: Vec<i64> = s.split_whitespace().filter_map(|x| x.parse().ok()).collect();
    if v.len() >= 4 && v[..4].iter().all(|n| *n >= 0) {
        let (mx, my) = if v.len() >= 6 { (v[4] as i32, v[5] as i32) } else { (0, 0) };
        Some((v[0] as u32, v[1] as u32, v[2] as u32, v[3] as u32, mx, my))
    } else {
        None
    }
}

pub fn is_blocked(list: &str, title: &str) -> bool {
    let t = title.to_lowercase();
    list.split([',', ';'])
        .map(|s| s.trim().to_lowercase())
        .any(|s| !s.is_empty() && t.contains(&s))
}

pub fn copy_text(s: &str) {
    if let Ok(mut cb) = arboard::Clipboard::new() {
        let _ = cb.set_text(s.to_string());
    }
}

pub fn copy_last(cfg: &Config) {
    if let Some(it) = list_items(&cfg.save_dir).first() {
        if let Ok(i) = image::open(&it.path) {
            copy_to_clipboard(&i.to_rgba8());
        }
    }
}

pub fn today_count(cfg: &Config) -> usize {
    let today = chrono::Local::now().date_naive();
    list_items(&cfg.save_dir)
        .iter()
        .filter(|i| chrono::DateTime::<chrono::Local>::from(i.modified).date_naive() == today)
        .count()
}

/// Envoie à la corbeille les captures plus vieilles que `cleanup_days` (les favoris sont épargnés).
pub fn cleanup_old(cfg: &Config) {
    if cfg.cleanup_days == 0 {
        return;
    }
    let limit = std::time::Duration::from_secs(cfg.cleanup_days as u64 * 86_400);
    let favs = load_favs();
    let now = SystemTime::now();
    for it in list_items(&cfg.save_dir) {
        let old = now.duration_since(it.modified).map(|d| d > limit).unwrap_or(false);
        if old && !favs.contains(&it.path) && trash::delete(&it.path).is_ok() {
            let _ = fs::remove_file(thumb_path(&it.path));
        }
    }
}

// ---------- fichiers dans le presse-papiers, import, état de la galerie ----------
/// Place des FICHIERS dans le presse-papiers (Ctrl+V dans l'Explorateur, un mail…).
pub fn copy_files(paths: &[PathBuf]) {
    if let Ok(mut cb) = arboard::Clipboard::new() {
        let _ = cb.set().file_list(paths);
    }
}

/// Copie une image (glissée dans la galerie) dans le dossier de captures.
pub fn import_file(cfg: &Config, p: &Path) -> bool {
    let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("").to_lowercase();
    if !matches!(ext.as_str(), "png" | "jpg" | "jpeg") {
        return false;
    }
    let Some(name) = p.file_stem().map(|s| s.to_string_lossy().to_string()) else { return false };
    let dir = PathBuf::from(&cfg.save_dir);
    if fs::create_dir_all(&dir).is_err() {
        return false;
    }
    let mut dest = dir.join(format!("{name}.{ext}"));
    let mut n = 2;
    while dest.exists() {
        dest = dir.join(format!("{name}_{n}.{ext}"));
        n += 1;
    }
    fs::copy(p, dest).is_ok()
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct UiState {
    pub thumb_w: f32,
    pub sort: u8, // 0 récentes, 1 anciennes, 2 nom, 3 taille
    pub favs_only: bool,
    pub sidebar: bool, // barre latérale ouverte ou réduite
    pub welcomed: bool, // écran d'accueil déjà vu
    pub slide_new_first: bool, // diaporama : du plus récent au plus ancien (sinon l'inverse)
}
impl Default for UiState {
    fn default() -> Self {
        Self { thumb_w: 250.0, sort: 0, favs_only: false, sidebar: true, welcomed: false, slide_new_first: false }
    }
}
fn ui_path() -> PathBuf {
    proj().config_dir().join("ui_state.toml")
}
pub fn load_ui() -> UiState {
    fs::read_to_string(ui_path()).ok().and_then(|s| toml::from_str(&s).ok()).unwrap_or_default()
}
pub fn save_ui(u: &UiState) {
    if let Some(d) = ui_path().parent() {
        let _ = fs::create_dir_all(d);
    }
    if let Ok(s) = toml::to_string(u) {
        let _ = fs::write(ui_path(), s);
    }
}

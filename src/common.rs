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
    Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY},
    UI::{
        HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
        WindowsAndMessaging::GetCursorPos,
    },
};

static BEEP: &[u8] = include_bytes!("../assets/beep.wav");
// sons de la vidéo (fabriqués par tools/make-sounds.py), distincts du bip des captures
static CLIP_SOUND: &[u8] = include_bytes!("../assets/clip.wav");
static REC_START_SOUND: &[u8] = include_bytes!("../assets/rec-start.wav");
static REC_STOP_SOUND: &[u8] = include_bytes!("../assets/rec-stop.wav");

/// Valeurs de départ d'avant la 1.5.6 : ce que vaut un réglage absent d'un fichier déjà là (écrit par une
/// version qui ne le connaissait pas). Une mise à jour n'active ainsi rien toute seule, le micro surtout ;
/// les valeurs de départ d'aujourd'hui (`Default`) sont pour une première installation.
mod before {
    pub fn yes() -> bool {
        true
    }
    pub fn name() -> String {
        "{date}_{time}".into()
    }
    pub fn gif_fps() -> u32 {
        15
    }
    pub fn slide_secs() -> u32 {
        3
    }
}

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
    pub hotkey_gif: String,     // zone → GIF : enregistre une zone en GIF animé (encore : arrête)
    pub hotkey_clip: String,    // vidéo : garde les dernières secondes (replay) dans un clip
    pub hotkey_record: String,  // vidéo : démarre / arrête un enregistrement de l'écran
    pub interval_secs: u32,     // intervalle du timelapse
    pub blocklist: String,      // fenêtres à ne jamais capturer (mots séparés par des virgules) : images, textes, GIF
    pub blocklist_video: String, // la même chose pour les vidéos et les clips : l'image est cachée pendant ce temps
    pub blocklist_mute: bool,   // … et le son coupé (désactivé au départ : le son continue)
    pub cleanup_days: u32,      // 0 = jamais ; sinon corbeille des captures plus vieilles (favoris épargnés)
    pub editor: String,         // éditeur externe (vide = Paint)
    pub monitor_mode: String,   // "primary" | "cursor" | "all"
    pub target_width: u32,      // 0 = résolution native, sinon largeur de sortie (3840 = 4K)
    pub delay_secs: u32,
    pub save_dir: String,
    #[serde(default = "before::name")]
    pub name_template: String,  // {window} {app} {date} {time} {year} {month} {day} {res} {n}
    pub format: String,         // "png" | "jpg"
    pub jpg_quality: u8,
    pub png_level: u8,          // 0 rapide, 1 normal, 2 maximal
    pub folder_per_kind: bool,  // un dossier par type (Captures, GIF, Videos, Clips : voir kinds.rs) ; les deux suivants se font dedans
    pub folder_per_window: bool,
    pub folder_per_month: bool, // un sous-dossier par mois (« 2026-12 ») ; ignoré si « par fenêtre » est activé
    pub cursor: bool,           // la souris apparaît dans les captures (sauf une zone choisie à la souris)
    pub clipboard: bool,
    #[serde(default)]
    pub sound: bool,
    pub flash: bool,
    pub preview: bool,          // aperçu flottant après une capture (Copier, Annoter, Épingler, Supprimer)
    #[serde(default = "before::yes")]
    pub loupe: bool,            // loupe au pixel près pendant la sélection d'une zone
    #[serde(default = "before::gif_fps")]
    pub gif_fps: u32,           // images par seconde des GIF enregistrés
    pub gif_cursor: bool,       // la souris apparaît dans les GIF
    #[serde(default)]
    pub gif_countdown: bool,    // compte à rebours de 3 secondes avant un enregistrement GIF
    #[serde(default = "before::yes")]
    pub gif_estimate: bool,     // éditeur de GIF : poids estimé recalculé à chaque changement (sinon à la demande)
    pub theme: String,          // "dark" | "light"
    pub accent: [u8; 3],        // couleur d'accent fixe (utilisée quand accent_auto est faux)
    #[serde(default)]           // ancienne config sans ce réglage : on garde la couleur fixe choisie
    pub accent_auto: bool,      // vrai : l'accent suit le thème (couleur propre à chaque thème)
    pub tray_menu: String,      // "modern" (menu dessiné par l'appli) | "native" (menu Windows)
    pub language: String,       // "auto" (langue de Windows) | "fr" | "en" | "es" | "de" | "zh"
    #[serde(default = "before::slide_secs")]
    pub slide_secs: u32,        // durée d'affichage de chaque image du diaporama (secondes)
    pub slide_gif_full: bool,   // diaporama : un GIF reste affiché jusqu'à la fin de son animation
    pub open_at_launch: bool,   // lancé à la main (pas avec Windows) : la fenêtre s'ouvre en plus du tray
    pub gallery_home: String,   // page « Galerie » : "breathe" (logo qui respire) ou "still" (logo fixe)
    pub palette_recent: bool,   // palette de commandes : montrer (et retenir) les dernières commandes lancées
    pub no_anim: bool,          // animations désactivées partout (tout apparaît et change d'un coup)
    // ----- vidéo (moteur OBS téléchargé à part, voir obsrt.rs ; réglages traduits dans vidcfg.rs) -----
    pub video: bool,              // vidéo activée : raccourcis, replay
    pub video_buffer: bool,       // replay buffer : les dernières secondes restent en mémoire
    pub video_buffer_secs: u32,   // durée gardée par le replay
    pub video_buffer_mb: u32,     // mémoire maximale du replay (Mo)
    pub video_buffer_reset: bool, // après un clip, le replay repart de zéro
    pub video_preset: String,     // "light" | "standard" | "quality" | "custom"
    pub video_encoder: String,    // personnalisé : "auto" (la meilleure carte graphique) | "nvenc" | "amf" | "qsv" | "x264" (CPU)
    pub video_codec: String,      // personnalisé : "h264" | "hevc" | "av1"
    pub video_cq: u32,            // personnalisé : qualité constante (plus bas : plus net et plus lourd)
    pub video_fps: u32,           // personnalisé : images par seconde
    pub video_height: u32,        // personnalisé : hauteur de l'image (0 : celle de l'écran)
    pub video_monitor: String,    // "primary" | "cursor" (écran sous la souris au démarrage) | nom d'un écran (« \\.\DISPLAY2 »)
    pub video_stretch: bool,      // capture de jeu : un jeu en 4:3 est étiré en 16:9 (pas de bandes noires)
    pub video_cursor: bool,       // la souris apparaît dans les vidéos
    pub video_true_colors: bool,  // écran en HDR : les couleurs comme on les voit (sinon OBS assombrit tout)
    pub video_game: bool,         // capture de jeu par injection (avertissement à l'activation)
    #[serde(default = "before::yes")]
    pub video_notify: bool,       // petite notification après un clip ou un enregistrement
    pub video_countdown: bool,    // compte à rebours de 3 secondes avant un enregistrement
    pub video_rec_max: u32,       // un enregistrement s'arrête tout seul après ce temps (minutes, 0 = jamais)
    pub video_awake: bool,        // ni veille ni écran éteint pendant un enregistrement
    pub video_copy: bool,         // le fichier du clip ou de l'enregistrement va dans le presse-papiers
    pub video_preview: bool,      // aperçu flottant après un clip ou un enregistrement (à part de celui des captures)
    pub video_audio: bool,        // son du PC dans les vidéos
    pub video_audio_game: bool,   // seulement le son du jeu en plein écran (sinon tout le PC)
    pub video_audio_vol: u32,     // volume du son du PC, en %
    #[serde(default)]
    pub video_mic: bool,          // micro dans les vidéos
    pub video_mic_device: String, // "default" (celui de Windows) ou l'identifiant d'un micro
    pub video_mic_vol: u32,       // volume du micro, en %
    pub video_mic_noise: bool,    // réduction de bruit du micro
    #[serde(default)]
    pub video_tracks: bool,       // en plus du mélange : le son du PC et le micro chacun sur sa piste
    pub player_volume: u32,       // volume du lecteur de la galerie, en %
    pub player_muted: bool,       // lecteur de la galerie muet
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
            hotkey_gif: "Ctrl+Shift+F11".into(),
            hotkey_clip: "Alt+F10".into(),
            hotkey_record: "Ctrl+F10".into(),
            interval_secs: 30,
            blocklist: String::new(),
            blocklist_video: String::new(),
            blocklist_mute: false,
            cleanup_days: 0,
            editor: "mspaint".into(),
            monitor_mode: "primary".into(),
            target_width: 0,
            delay_secs: 0,
            save_dir: dir.to_string_lossy().into(),
            name_template: "{app}_{date}".into(),
            format: "png".into(),
            jpg_quality: 90,
            png_level: 0,
            folder_per_kind: true,
            folder_per_window: false,
            folder_per_month: false,
            cursor: true,
            clipboard: false, // à activer dans les paramètres si on le souhaite
            sound: true,
            flash: true,
            preview: false, // désactivé par défaut : l'appli reste discrète
            loupe: false,
            gif_fps: 20,
            gif_cursor: true,
            gif_countdown: true,
            gif_estimate: false,
            theme: if windows_light_mode() { "light" } else { "dark" }.into(), // comme Windows
            accent: [59, 130, 246],
            accent_auto: true,
            tray_menu: "modern".into(),
            language: "auto".into(),
            slide_secs: 5,
            slide_gif_full: true,
            open_at_launch: false,
            gallery_home: "still".into(),
            palette_recent: true,
            no_anim: false,
            video: false, // à activer soi-même : le moteur se télécharge à part
            video_buffer: true,
            video_buffer_secs: 30,
            video_buffer_mb: 512,
            video_buffer_reset: true,
            video_preset: "standard".into(),
            video_encoder: "auto".into(),
            video_codec: "h264".into(),
            video_cq: crate::vidcfg::SHARP,
            video_fps: 60,
            video_height: 1080,
            video_monitor: "primary".into(),
            video_stretch: true,
            video_cursor: true,
            video_true_colors: true,
            video_game: false,
            video_notify: false,
            video_countdown: false,
            video_rec_max: 0,
            video_awake: true,
            video_copy: false,
            video_preview: false,
            video_audio: true,
            video_audio_game: false,
            video_audio_vol: 100,
            video_mic: true,
            video_mic_device: "default".into(),
            video_mic_vol: 100,
            video_mic_noise: true,
            video_tracks: true,
            player_volume: 100,
            player_muted: false,
        }
    }
}

fn proj() -> directories::ProjectDirs {
    directories::ProjectDirs::from("", "", "Shirokap").expect("dossier utilisateur introuvable")
}
/// Dossier des données locales de Shirokap (journaux, moteur vidéo…).
pub fn data_local_dir() -> PathBuf {
    proj().data_local_dir().to_path_buf()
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

/// Nombre de raccourcis (les deux derniers sont ceux de la vidéo).
pub const HOTKEYS: usize = 11;

/// Les raccourcis de la config, dans l'ordre des `Keys` du démon.
pub fn hotkey_names(c: &Config) -> [&String; HOTKEYS] {
    [
        &c.hotkey,
        &c.hotkey_region,
        &c.hotkey_window,
        &c.hotkey_last_region,
        &c.hotkey_gallery,
        &c.hotkey_region_clip,
        &c.hotkey_picker,
        &c.hotkey_ocr,
        &c.hotkey_gif,
        &c.hotkey_clip,
        &c.hotkey_record,
    ]
}

/// Le champ de la config du raccourci `idx` (même ordre que `hotkey_names`).
pub fn hotkey_mut(c: &mut Config, idx: usize) -> &mut String {
    match idx {
        0 => &mut c.hotkey,
        1 => &mut c.hotkey_region,
        2 => &mut c.hotkey_window,
        3 => &mut c.hotkey_last_region,
        4 => &mut c.hotkey_gallery,
        5 => &mut c.hotkey_region_clip,
        6 => &mut c.hotkey_picker,
        7 => &mut c.hotkey_ocr,
        8 => &mut c.hotkey_gif,
        9 => &mut c.hotkey_clip,
        _ => &mut c.hotkey_record,
    }
}

/// Le démon enregistre-t-il ce raccourci ? Ceux de la vidéo seulement quand elle est activée (sinon
/// Alt+F10 et Ctrl+F10 restent libres pour les autres programmes).
pub fn hotkey_used(c: &Config, idx: usize) -> bool {
    idx < 9 || (c.video && crate::obsrt::installed())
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
            c.own = hotkey_names(&cfg).iter().enumerate().filter(|(i, _)| hotkey_used(&cfg, *i)).filter_map(|(_, s)| s.parse().ok()).collect();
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

/// Dernier exe pour lequel on a signalé que la tâche « en administrateur » lance un autre Shirokap :
/// on ne rouvre pas les paramètres à chaque démarrage pour la même raison.
pub fn admin_notice_path() -> PathBuf {
    proj().data_local_dir().join("admin_notice")
}

/// Laissé par un Shirokap qui redémarre en administrateur depuis les paramètres : le nouveau les rouvre.
pub fn reopen_settings_path() -> PathBuf {
    proj().data_local_dir().join("reopen_settings")
}

/// Demande à l'enregistrement GIF en cours : « stop » (enregistrer le GIF) ou « cancel ».
pub fn gif_cmd_path() -> PathBuf {
    proj().data_local_dir().join("gif_cmd")
}

pub fn gallery_cmd_path() -> PathBuf {
    proj().data_local_dir().join("gallery_cmd.txt")
}
pub fn config_mtime() -> Option<SystemTime> {
    fs::metadata(config_path()).and_then(|m| m.modified()).ok()
}
impl Config {
    /// Lit des réglages écrits dans un fichier (les nôtres, ou un fichier importé). Jusqu'à la 1.5.2, une
    /// seule liste de fenêtres sensibles : ses mots valent aussi pour les vidéos.
    pub fn parse(s: &str) -> Result<Self, toml::de::Error> {
        let mut c = toml::from_str::<Config>(s)?;
        if !s.contains("blocklist_video") {
            c.blocklist_video = c.blocklist.clone();
        }
        Ok(c)
    }
    pub fn load() -> Self {
        match fs::read_to_string(config_path()) {
            Ok(s) => match Config::parse(&s) {
                Ok(mut c) => {
                    // chaque programme (galerie, menu, notifications…) lit ce réglage avec la config
                    crate::motion::set_off(c.no_anim);
                    // la constellation des versions de test n'existe plus : le logo qui respire la remplace
                    if c.gallery_home != "still" {
                        c.gallery_home = "breathe".into();
                    }
                    c
                }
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
            write_shared(&p, &s);
        }
    }
}

/// Écrit un petit fichier que plusieurs programmes de Shirokap lisent (réglages, favoris…) : à côté, puis
/// renommé. Celui qui le lit au même moment voit l'ancien ou le nouveau, jamais un fichier vide ou coupé
/// (le tray prenait alors les réglages de départ, et pouvait les enregistrer à la place des vrais).
pub fn write_shared(path: &Path, text: &str) {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let tmp = path.with_file_name(format!("{name}.{}.tmp", std::process::id()));
    if fs::write(&tmp, text).is_ok() {
        for _ in 0..10 {
            if fs::rename(&tmp, path).is_ok() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5)); // lu à cet instant (un antivirus…)
        }
        let _ = fs::remove_file(&tmp);
    }
    let _ = fs::write(path, text);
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

/// Une fenêtre réduite dans la barre des tâches revient, comme elle était (agrandie si elle l'était). Les
/// autres ne bougent pas : sur une fenêtre agrandie ou calée sur un bord, SW_RESTORE la remettait à sa
/// taille de départ.
pub fn unminimize(hwnd: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, ShowWindow, SW_RESTORE};
    unsafe {
        if IsIconic(hwnd as _) != 0 {
            ShowWindow(hwnd as _, SW_RESTORE);
        }
    }
}

/// Montre l'aperçu flottant de la capture `path` (s'il est activé dans les réglages : un réglage pour
/// les captures et les GIF, un autre pour les vidéos et les clips).
pub fn show_preview(cfg: &Config, path: &Path) {
    if if is_video(path) { cfg.video_preview } else { cfg.preview } {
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

/// Emplacement ACTUEL de l'exe de Shirokap. Windows laisse déplacer l'exe d'un programme qui tourne
/// (dans le même disque), mais `current_exe` donne toujours l'emplacement du lancement : relancer
/// Shirokap (galerie, menu, zone…) échouerait. On garde donc un accès au fichier lui-même, ouvert au
/// premier appel, qui suit ses déplacements. À appeler tôt (le démon le fait au démarrage).
pub fn self_exe() -> Option<PathBuf> {
    use std::sync::OnceLock;
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, GetFinalPathNameByHandleW, FILE_FLAG_BACKUP_SEMANTICS, FILE_NAME_NORMALIZED, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE,
        FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    static HANDLE: OnceLock<isize> = OnceLock::new();
    let launched = std::env::current_exe().ok();
    let h = *HANDLE.get_or_init(|| {
        let Some(p) = launched.as_ref() else { return 0 };
        let w: Vec<u16> = p.as_os_str().to_string_lossy().encode_utf16().chain([0]).collect();
        // partage complet : ce handle n'empêche ni de déplacer, ni de renommer, ni de remplacer l'exe
        let h = unsafe {
            CreateFileW(
                w.as_ptr(),
                FILE_READ_ATTRIBUTES,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS,
                std::ptr::null_mut(),
            )
        };
        if h.is_null() || h as isize == -1 {
            0
        } else {
            h as isize
        }
    });
    if h != 0 {
        let mut buf = vec![0u16; 1024];
        let n = unsafe { GetFinalPathNameByHandleW(h as _, buf.as_mut_ptr(), buf.len() as u32, FILE_NAME_NORMALIZED) } as usize;
        if n > 0 && n < buf.len() {
            let s = String::from_utf16_lossy(&buf[..n]);
            // « \\?\C:\… » → « C:\… » ; « \\?\UNC\serveur\… » → « \\serveur\… »
            let s = if let Some(r) = s.strip_prefix("\\\\?\\UNC\\") {
                format!("\\\\{r}")
            } else {
                s.strip_prefix("\\\\?\\").unwrap_or(&s).to_string()
            };
            return Some(PathBuf::from(s));
        }
    }
    launched
}

pub fn spawn_self(args: &[&str]) -> Option<Child> {
    allow_foreground();
    match Command::new(self_exe()?).args(args).spawn() {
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
/// la précédente est remplacée. Le nom d'utilisateur Windows y est masqué, même
/// dans les lignes écrites par une ancienne version.
/// Renvoie le nom du fichier créé.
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
    fs::write(dir.join(&name), hide_user(&String::from_utf8_lossy(&all), &user_name())).ok()?;
    clear_log();
    Some(name)
}

/// Nom d'utilisateur Windows (vide si on ne le connaît pas).
pub fn user_name() -> String {
    std::env::var("USERNAME").unwrap_or_default()
}

/// Remplace le nom d'utilisateur Windows par « *** » dans tous les chemins d'un texte : le dossier qui suit
/// « Users » (quel que soit son nom, même abrégé par Windows), et tout dossier appelé comme `user`. Le reste
/// du texte ne change pas.
pub fn hide_user(text: &str, user: &str) -> String {
    let user = user.to_lowercase();
    let ends = |c: char| "\\/:*?\"<>|\r\n".contains(c); // interdits dans un nom de dossier
    let mut out = String::with_capacity(text.len());
    let (mut rest, mut last) = (text, "");
    while let Some(i) = rest.find(['\\', '/']) {
        let name = &rest[rest[..i].rfind(ends).map_or(0, |k| k + 1)..i];
        if !name.is_empty() {
            last = name; // vide entre deux barres (« C:\\\\Users ») : on garde le dossier d'avant
        }
        out.push_str(&rest[..=i]);
        rest = &rest[i + 1..];
        let dir = &rest[..rest.find(ends).unwrap_or(rest.len())];
        if !dir.is_empty() && (last.eq_ignore_ascii_case("users") || dir.to_lowercase() == user) {
            out.push_str("***");
            rest = &rest[dir.len()..];
            last = "";
        }
    }
    out + rest
}

/// Garde-fou du journal : des lignes écrites sans fin (à chaque image, par exemple) le rempliraient, et
/// effaceraient ce qui est utile.
struct Flood {
    since: Option<std::time::Instant>,
    lines: u32,
}

impl Flood {
    /// Lignes par minute, au plus, pour chaque partie de Shirokap (tray, galerie, enregistreur).
    const MAX: u32 = 200;

    /// Cette ligne peut-elle être écrite ? `Some(true)` : oui, mais c'est la dernière de cette minute.
    fn allow(&mut self, now: std::time::Instant) -> Option<bool> {
        if self.since.is_none_or(|t| now.duration_since(t).as_secs() >= 60) {
            (self.since, self.lines) = (Some(now), 0);
        }
        self.lines = self.lines.saturating_add(1);
        (self.lines <= Self::MAX).then_some(self.lines == Self::MAX)
    }
}

/// Ajoute une ligne au journal, sauf s'il y en a déjà eu beaucoup trop dans la minute.
pub fn log(msg: &str) {
    static FLOOD: std::sync::Mutex<Flood> = std::sync::Mutex::new(Flood { since: None, lines: 0 });
    // (sans attendre : si un autre fil écrit au même moment, la ligne passe)
    let last = match FLOOD.try_lock() {
        Ok(mut f) => match f.allow(std::time::Instant::now()) {
            Some(last) => last,
            None => return,
        },
        Err(_) => false,
    };
    write_log(msg);
    if last {
        write_log("too many lines: nothing more is written for the rest of this minute");
    }
}

/// Écrit une ligne dans le journal, avec l'heure et le programme.
fn write_log(msg: &str) {
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    append_log("shirokap", &format!("[{now}] [pid {}] {msg}", std::process::id()));
}

/// Ajoute une ligne au journal `name`.log (%LOCALAPPDATA%\Shirokap\data\logs), sans le nom d'utilisateur
/// Windows. Au-delà de 512 Ko, il repart de zéro ; une seule ancienne partie est gardée (`name`.old.log). Ne
/// bloque jamais : toute erreur d'écriture est ignorée.
pub fn append_log(name: &str, line: &str) {
    use std::io::Write;
    let dir = log_dir();
    let _ = fs::create_dir_all(&dir);
    let path = dir.join(format!("{name}.log"));
    if fs::metadata(&path).map(|m| m.len() > 512 * 1024).unwrap_or(false) {
        let _ = fs::rename(&path, dir.join(format!("{name}.old.log")));
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "{}", hide_user(line, &user_name()));
    }
}

/// Un plantage (panic) est écrit dans le journal avant la fermeture de l'appli ; un plantage du système
/// (accès mémoire interdit dans un pilote, un décodeur…) aussi, avec le module en cause et la pile.
pub fn install_panic_hook(mode: &'static str) {
    std::panic::set_hook(Box::new(move |info| {
        write_log(&format!("CRASH ({mode}, v{}): {info}", env!("CARGO_PKG_VERSION"))); // toujours écrit
    }));
    let _ = CRASH_MODE.set(mode);
    // tout ce dont l'écriture du plantage a besoin est prêt d'avance : au moment du plantage, rien n'est
    // réservé en mémoire (le tas peut être abîmé ou verrouillé par le fil qui plante)
    let _ = fs::create_dir_all(log_dir());
    let _ = CRASH_PATH.set(std::os::windows::ffi::OsStrExt::encode_wide(log_path().as_os_str()).chain([0]).collect());
    MAIN_THREAD.store(unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }, std::sync::atomic::Ordering::Relaxed);
    let prev = unsafe { windows_sys::Win32::System::Diagnostics::Debug::SetUnhandledExceptionFilter(Some(native_crash)) };
    if let Some(f) = prev {
        PREV_FILTER.store(f as usize, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Remet notre filtre de plantage s'il a été remplacé (un pilote graphique peut poser le sien après
/// nous) ; l'autre est gardé et appelé après le nôtre. À appeler de temps en temps (la galerie le fait à
/// chaque image).
pub fn keep_crash_filter() {
    use std::sync::atomic::Ordering::Relaxed;
    let prev = unsafe { windows_sys::Win32::System::Diagnostics::Debug::SetUnhandledExceptionFilter(Some(native_crash)) };
    if let Some(f) = prev {
        if f as usize != native_crash as *const () as usize && PREV_FILTER.swap(f as usize, Relaxed) != f as usize {
            log("crash filter was replaced by another module, put back");
        }
    }
}

/// Le fil courant porte ce rôle dans les rapports de plantage (« video decode »…).
pub fn thread_role(role: &'static str) {
    ROLE.with(|r| r.set(role));
}

thread_local! {
    static ROLE: std::cell::Cell<&'static str> = const { std::cell::Cell::new("") };
}
static CRASH_MODE: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
static CRASH_PATH: std::sync::OnceLock<Vec<u16>> = std::sync::OnceLock::new();
static MAIN_THREAD: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static PREV_FILTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Texte écrit sur la pile (pas de mémoire réservée), coupé s'il déborde.
struct StackText {
    b: [u8; 2048],
    n: usize,
}

impl std::fmt::Write for StackText {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        let k = s.len().min(self.b.len() - self.n);
        self.b[self.n..self.n + k].copy_from_slice(&s.as_bytes()[..k]);
        self.n += k;
        Ok(())
    }
}

/// Nom du module (dll, exe) qui contient cette adresse, et l'adresse relative à son début.
unsafe fn module_at(addr: usize, out: &mut StackText) {
    use std::fmt::Write;
    use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT};
    let mut module = std::ptr::null_mut();
    if GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, addr as *const u16, &mut module) == 0 {
        let _ = write!(out, "?+0x{addr:X}");
        return;
    }
    let mut buf = [0u16; 260];
    let n = GetModuleFileNameW(module, buf.as_mut_ptr(), buf.len() as u32) as usize;
    let name = &buf[..n];
    let start = name.iter().rposition(|&c| c == b'\\' as u16).map(|i| i + 1).unwrap_or(0);
    for c in char::decode_utf16(name[start..].iter().copied()) {
        let _ = out.write_char(c.unwrap_or('?'));
    }
    let _ = write!(out, "+0x{:X}", addr.wrapping_sub(module as usize));
}

/// Plantage hors de Rust : code de l'exception, module où il a eu lieu, fil et pile (modules et
/// adresses), dans le journal. Windows termine ensuite l'appli comme d'habitude.
unsafe extern "system" fn native_crash(info: *const windows_sys::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS) -> i32 {
    use std::fmt::Write;
    use std::sync::atomic::Ordering::Relaxed;
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE, SYSTEMTIME},
        Storage::FileSystem::{CreateFileW, WriteFile, FILE_APPEND_DATA, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_ALWAYS},
        System::{
            Diagnostics::Debug::{RtlLookupFunctionEntry, RtlVirtualUnwind, CONTEXT, UNW_FLAG_NHANDLER},
            SystemInformation::GetLocalTime,
            Threading::{GetCurrentProcessId, GetCurrentThreadId, GetCurrentThreadStackLimits},
        },
    };
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let rec = if info.is_null() { std::ptr::null_mut() } else { (*info).ExceptionRecord };
    if !rec.is_null() && !ONCE.swap(true, Relaxed) {
        let mut t = StackText { b: [0; 2048], n: 0 };
        let mut st: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut st);
        let code = (*rec).ExceptionCode as u32;
        let _ = write!(
            t,
            "[{:04}-{:02}-{:02} {:02}:{:02}:{:02}] [pid {}] CRASH ({}, v{}, ",
            st.wYear,
            st.wMonth,
            st.wDay,
            st.wHour,
            st.wMinute,
            st.wSecond,
            GetCurrentProcessId(),
            CRASH_MODE.get().copied().unwrap_or("?"),
            env!("CARGO_PKG_VERSION")
        );
        let role = ROLE.try_with(|r| r.get()).unwrap_or("");
        if GetCurrentThreadId() == MAIN_THREAD.load(Relaxed) {
            let _ = write!(t, "main thread");
        } else if !role.is_empty() {
            let _ = write!(t, "{role} thread");
        } else {
            let _ = write!(t, "thread {}", GetCurrentThreadId());
        }
        let _ = write!(t, "): exception 0x{code:08X}");
        if code == 0xC000_0005 && (*rec).NumberParameters >= 2 {
            let what = match (*rec).ExceptionInformation[0] {
                0 => "reading",
                1 => "writing",
                _ => "executing",
            };
            let _ = write!(t, " {what} 0x{:X}", (*rec).ExceptionInformation[1]);
        }
        let _ = write!(t, " in ");
        module_at((*rec).ExceptionAddress as usize, &mut t);
        // la pile du fil qui plante, depuis l'endroit du plantage
        let ctx_ptr = (*info).ContextRecord;
        if !ctx_ptr.is_null() {
            let mut ctx: CONTEXT = *ctx_ptr;
            let (mut low, mut high) = (0usize, 0usize);
            GetCurrentThreadStackLimits(&mut low, &mut high);
            let _ = write!(t, "; stack:");
            for _ in 0..24 {
                let pc = ctx.Rip;
                if pc == 0 {
                    break;
                }
                let _ = write!(t, " ");
                module_at(pc as usize, &mut t);
                let mut base = 0u64;
                let f = RtlLookupFunctionEntry(pc, &mut base, std::ptr::null_mut());
                if f.is_null() {
                    // fonction « feuille » : l'adresse de retour est au sommet de la pile
                    let sp = ctx.Rsp as usize;
                    if sp < low || sp + 8 > high {
                        break;
                    }
                    ctx.Rip = *(sp as *const u64);
                    ctx.Rsp += 8;
                } else {
                    let (mut data, mut frame) = (std::ptr::null_mut(), 0u64);
                    RtlVirtualUnwind(UNW_FLAG_NHANDLER, base, pc, f, &mut ctx, &mut data, &mut frame, std::ptr::null_mut());
                }
                let sp = ctx.Rsp as usize;
                if sp < low || sp >= high {
                    break;
                }
            }
        }
        let _ = t.write_char('\n');
        if let Some(path) = CRASH_PATH.get() {
            let h = CreateFileW(path.as_ptr(), FILE_APPEND_DATA, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, std::ptr::null(), OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, std::ptr::null_mut());
            if h != INVALID_HANDLE_VALUE {
                let mut written = 0u32;
                WriteFile(h, t.b.as_ptr(), t.n as u32, &mut written, std::ptr::null_mut());
                CloseHandle(h);
            }
        }
    }
    // un autre filtre posé avant le nôtre (un pilote…) garde sa chance
    let prev = PREV_FILTER.load(Relaxed);
    if prev != 0 {
        let f: windows_sys::Win32::System::Diagnostics::Debug::LPTOP_LEVEL_EXCEPTION_FILTER = std::mem::transmute::<usize, _>(prev);
        if let Some(f) = f {
            return f(info);
        }
    }
    0 // EXCEPTION_CONTINUE_SEARCH
}
/// « à l'instant », « il y a 5 min », « il y a 2 h », « hier », « il y a 3 jours ».
pub fn ago(t: SystemTime) -> String {
    let s = SystemTime::now().duration_since(t).map(|d| d.as_secs()).unwrap_or(0);
    let day = |t: SystemTime| chrono::DateTime::<chrono::Local>::from(t).date_naive();
    let days = (day(SystemTime::now()) - day(t)).num_days();
    if s < 60 {
        crate::i18n::tr("à l'instant").to_string()
    } else if s < 3600 {
        crate::i18n::trf("il y a {0} min", &[&(s / 60)])
    } else if days == 0 {
        crate::i18n::trf("il y a {0} h", &[&(s / 3600)])
    } else if days == 1 {
        crate::i18n::tr("hier").to_string()
    } else {
        crate::i18n::trf("il y a {0} jours", &[&days])
    }
}

/// Position de la souris à l'écran (pixels réels).
pub fn cursor_pos() -> (i32, i32) {
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}
/// Capture l'écran qui contient le curseur. Renvoie aussi la position (x, y) de cet écran.
pub fn monitor_shot_at_cursor() -> Option<(RgbaImage, i32, i32)> {
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    let m = xcap::Monitor::from_point(p.x, p.y).ok()?;
    let (mx, my) = (m.x().ok()?, m.y().ok()?);
    // sans le pointeur : on y choisit une zone à la souris, il resterait figé sur l'image
    Some((opaque(crate::capture::monitor(&m, false)?), mx, my))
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

/// Fichier de travail à côté de `dst` pendant qu'il s'écrit (export d'une vidéo, d'un GIF, import) : caché
/// de la galerie, avec le numéro du programme pour `clean_work_files`.
pub fn work_file(dst: &Path, what: &str) -> PathBuf {
    dst.with_file_name(format!(".shirokap-{what}-{}.part", std::process::id()))
}

/// Le numéro du programme qui écrit (ou écrivait) ce fichier de travail ; None si ce n'en est pas un.
/// (« .shirokap-export-1234-0.part », « .shirokap-gif-1234.part », « .import-1234.part »)
fn work_owner(name: &str) -> Option<u32> {
    let s = name.strip_suffix(".part")?;
    let s = ["export-", "gif-", "import-"].iter().find_map(|w| s.strip_prefix(".shirokap-")?.strip_prefix(w)).or_else(|| s.strip_prefix(".import-"))?;
    s.split('-').next()?.parse().ok()
}

/// Fichiers de travail laissés par un export ou un import interrompu net (galerie fermée au milieu,
/// plantage, PC éteint) : incomplets, ils ne servent plus à rien et peuvent peser lourd. Effacés, sauf ceux
/// d'un Shirokap encore ouvert.
pub fn clean_work_files(root: &str) {
    for e in crate::kinds::folders(Path::new(root)).iter().filter_map(|(d, _)| fs::read_dir(d).ok()).flatten().flatten() {
        let Some(pid) = work_owner(&e.file_name().to_string_lossy()) else { continue };
        let alive = pid == std::process::id() || crate::daemon::exe_of(pid).is_some_and(|x| x.contains("shirokap"));
        if !alive && e.path().is_file() {
            let size = e.metadata().map(|m| m.len()).unwrap_or(0);
            match fs::remove_file(e.path()) {
                Ok(()) => log(&format!("leftover of an interrupted export removed ({} KB)", size / 1024)),
                Err(e) => log(&format!("leftover of an interrupted export not removed: {e}")),
            }
        }
    }
}

/// Nom provisoire d'une image pendant qu'elle s'écrit (peut-être par un autre Shirokap : zone, éditeur).
fn part_of(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(".part");
    s.into()
}

/// Écrit un fichier d'un coup : d'abord sous un nom provisoire (`….part`, ignoré par la galerie),
/// puis renommé. La galerie ne voit jamais une image à moitié écrite (sinon sa miniature reste grise).
fn write_whole(path: &Path, write: impl FnOnce(std::io::BufWriter<fs::File>) -> Option<()>) -> Option<()> {
    let tmp = part_of(path);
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

/// Le bip de fin de capture (assets/beep.wav, intégré dans l'exe). `wait` : attend la fin du son (à appeler
/// depuis un fil à part), pour un programme qui se ferme juste après. Sinon il se joue tout seul, et un
/// nouveau bip remplace celui en cours : des captures en rafale ne font pas la queue derrière leurs bips.
pub fn beep(wait: bool) {
    unsafe { PlaySoundW(BEEP.as_ptr() as *const u16, std::ptr::null_mut(), SND_MEMORY | if wait { 0 } else { SND_ASYNC }) };
}

/// Sons de la vidéo : clip gardé, début et fin d'un enregistrement.
#[derive(Clone, Copy)]
pub enum VideoSound {
    Clip,
    RecStart,
    RecStop,
}

/// Joue un son de la vidéo. Lecture synchrone : à appeler depuis un fil à part.
pub fn video_sound(s: VideoSound) {
    let data = match s {
        VideoSound::Clip => CLIP_SOUND,
        VideoSound::RecStart => REC_START_SOUND,
        VideoSound::RecStop => REC_STOP_SOUND,
    };
    unsafe { PlaySoundW(data.as_ptr() as *const u16, std::ptr::null_mut(), SND_MEMORY) };
}

/// Chemin d'une nouvelle capture : dossier (par type, par fenêtre, par mois), nom selon le modèle, et un
/// numéro si le nom est déjà pris. Crée le dossier. `kind` : son type (voir kinds.rs) ; `ext` : « png »,
/// « jpg », « gif » ou « mp4 » ; `res` : sa taille ; `busy` : noms déjà donnés à des images pas encore écrites.
pub fn capture_path(cfg: &Config, title: &str, app: &str, kind: u8, ext: &str, res: (u32, u32), busy: &[PathBuf]) -> Option<PathBuf> {
    let mut title = clean(title, 40);
    if title.is_empty() {
        title = "Bureau".into();
    }
    let now = chrono::Local::now();
    let mut dir = PathBuf::from(&cfg.save_dir);
    if cfg.folder_per_kind {
        let d = dir.join(crate::kinds::dir_name(kind));
        // (impossible à créer, par exemple un fichier de ce nom : la capture n'est pas perdue pour autant)
        if fs::create_dir_all(&d).is_ok() {
            dir = d;
        }
    }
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
            .replace("{res}", &format!("{}x{}", res.0, res.1))
            .replace("{n}", &n_str),
        120,
    );
    let name = if name.is_empty() { "capture".to_string() } else { name };

    fs::create_dir_all(&dir).ok()?;
    let mut path = dir.join(format!("{name}.{ext}"));
    let mut n = 2;
    while path.exists() || part_of(&path).exists() || busy.contains(&path) {
        path = dir.join(format!("{name}_{n}.{ext}"));
        n += 1;
    }
    Some(path)
}

/// Redimensionne (4K…), nomme, sauvegarde, crée la miniature, copie. Renvoie le chemin.
/// `title` : titre de la fenêtre active au moment de la capture ; `app` : nom de son programme (« chrome »).
pub fn finish(cfg: &Config, mut img: RgbaImage, title: &str, app: &str) -> Option<PathBuf> {
    if cfg.target_width > 0 && img.width() != cfg.target_width {
        let h = (img.height() as u64 * cfg.target_width as u64 / img.width().max(1) as u64).max(1) as u32;
        img = image::imageops::resize(&img, cfg.target_width, h, FilterType::Lanczos3);
    }
    let jpg = cfg.format == "jpg";
    // deux captures coup sur coup s'écrivent en même temps, et le modèle de nom n'a pas forcément l'heure :
    // le nom est réservé tout de suite, la seconde prend le numéro suivant au lieu d'écraser la première
    static WRITING: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());
    let path = {
        let mut w = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        let p = capture_path(cfg, title, app, crate::kinds::CAPTURE, if jpg { "jpg" } else { "png" }, (img.width(), img.height()), &w)?;
        w.push(p.clone());
        p
    };
    // la miniature d'abord : quand l'image apparaît dans la galerie, sa miniature est déjà prête
    make_thumb(&img, &thumb_path(&path));
    let ok = if jpg { save_jpeg(&img, &path, cfg.jpg_quality) } else { save_png(&img, &path, cfg.png_level) };
    WRITING.lock().unwrap_or_else(|e| e.into_inner()).retain(|p| *p != path);
    if ok.is_none() {
        log(&format!("failed to write file: {}", path.display()));
        let _ = fs::remove_file(thumb_path(&path));
        return None;
    }
    if cfg.clipboard {
        copy_to_clipboard(&img);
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
    write_shared(&fav_path(), &txt.join("\n"));
}

// ---------- liste des captures ----------
pub struct Item {
    pub path: PathBuf,
    pub folder: String, // sous-dossier (par fenêtre, par mois…) ; vide : directement dans le dossier, ou dans celui de son type
    pub modified: SystemTime,
    pub size: u64,
}

pub fn list_items(root: &str) -> Vec<Item> {
    let mut out = Vec::new();
    for (dir, folder) in crate::kinds::folders(Path::new(root)) {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = e.path();
            if !crate::kinds::shown(&path) {
                continue;
            }
            if let Ok(m) = e.metadata() {
                if let Ok(t) = m.modified() {
                    out.push(Item { path, folder: folder.clone(), modified: t, size: m.len() });
                }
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

/// Donné par la clé « Run » : Shirokap est lancé par Windows, pas par l'utilisateur.
pub const STARTUP_ARG: &str = "--with-windows";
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

/// Lancé avec Windows : par la clé « Run » du registre, ou par la tâche planifiée en administrateur.
pub fn autostart_enabled() -> bool {
    run_key_enabled() || admin_task_exists()
}
/// La clé « Run » (lancement avec Windows sans droits administrateur) est-elle présente ?
pub fn run_key_enabled() -> bool {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_ANY};
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, name) = (w(RUN_KEY.trim_start_matches("HKCU\\")), w("Shirokap"));
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_ANY, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) == 0 }
}
/// Lancement avec Windows, sans droits administrateur (clé « Run »). Le désactiver retire aussi la tâche
/// en administrateur, ce qui demande une confirmation de Windows : à appeler hors du fil de l'interface.
pub fn set_autostart(on: bool) {
    if !on && admin_task_exists() {
        let _ = set_admin_start(false);
    }
    set_run_key(on);
}

/// La clé « Run » seule (lancement avec Windows sans droits administrateur).
pub fn set_run_key(on: bool) {
    if on {
        // si l'entrée avait été désactivée dans le Gestionnaire des tâches, on la réactive
        hidden(Command::new("reg").args([
            "delete",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run",
            "/v",
            "Shirokap",
            "/f",
        ]));
        let exe = self_exe().map(|p| p.display().to_string()).unwrap_or_default();
        let val = format!("\"{exe}\" {STARTUP_ARG}");
        hidden(Command::new("reg").args(["add", RUN_KEY, "/v", "Shirokap", "/t", "REG_SZ", "/d", val.as_str(), "/f"]));
    } else {
        hidden(Command::new("reg").args(["delete", RUN_KEY, "/v", "Shirokap", "/f"]));
    }
}

/// Programme que lance la clé « Run ».
fn run_key_target() -> Option<String> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, name) = (w(RUN_KEY.trim_start_matches("HKCU\\")), w("Shirokap"));
    let mut buf = [0u16; 1024];
    let mut len = size_of_val(&buf) as u32; // en octets
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr() as _, &mut len) };
    (r == 0).then(|| String::from_utf16_lossy(&buf[..buf.iter().position(|c| *c == 0).unwrap_or(buf.len())]))
}

/// Ce chemin mène-t-il à un AUTRE Shirokap que celui-ci, encore là ?
fn other_shirokap(target: &str) -> bool {
    // entre guillemets (clé « Run », avec un argument derrière) ou tel quel (tâche)
    let t = Path::new(target.trim().strip_prefix('"').map_or(target.trim(), |t| t.split('"').next().unwrap_or(t)));
    let norm = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().to_lowercase();
    t.exists() && self_exe().is_some_and(|me| norm(t) != norm(&me))
}

/// Désinstallation de la version portable : ne plus lancer CET exe avec Windows (clé « Run » et tâche en
/// administrateur, que Windows demande de confirmer). Le démarrage d'un autre Shirokap ne change pas.
/// Renvoie faux si la tâche est toujours là. Bloquant.
pub fn forget_autostart() -> bool {
    if run_key_target().is_some_and(|t| !other_shirokap(&t)) {
        set_run_key(false);
    }
    if !admin_task_exists() || admin_task_target().is_some_and(|t| other_shirokap(&t)) {
        return true;
    }
    run_elevated("schtasks", &format!("/Delete /TN {ADMIN_TASK} /F")) == Ok(0)
}

// ---------- démarrage en administrateur (tâche planifiée) ----------
/// Nom de la tâche planifiée qui lance Shirokap en administrateur à l'ouverture de session.
const ADMIN_TASK: &str = "Shirokap";
/// Argument passé par la tâche : le nouveau Shirokap attend que l'ancien se soit arrêté.
pub const ELEVATED_ARG: &str = "--elevated-start";

/// Ce processus tourne-t-il en administrateur ?
pub fn is_elevated() -> bool {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE},
        Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY},
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };
    unsafe {
        let mut tok: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut tok) == 0 {
            return false;
        }
        let mut e = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut len = 0u32;
        let ok = GetTokenInformation(tok, TokenElevation, &mut e as *mut _ as *mut _, size_of::<TOKEN_ELEVATION>() as u32, &mut len);
        CloseHandle(tok);
        ok != 0 && e.TokenIsElevated != 0
    }
}

/// Identifiant (SID) du compte qui lance Shirokap : la tâche planifiée tourne pour ce compte-là, même si
/// c'est un autre compte (administrateur) qui confirme sa création.
fn user_sid() -> Option<String> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, LocalFree, HANDLE},
        Security::{Authorization::ConvertSidToStringSidW, GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER},
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };
    unsafe {
        let mut tok: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut tok) == 0 {
            return None;
        }
        let mut buf = [0u64; 64]; // TOKEN_USER suivi du SID (aligné pour le pointeur qu'il contient)
        let mut len = 0u32;
        let ok = GetTokenInformation(tok, TokenUser, buf.as_mut_ptr() as _, size_of_val(&buf) as u32, &mut len);
        CloseHandle(tok);
        if ok == 0 {
            return None;
        }
        let tu = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut s: windows_sys::core::PWSTR = std::ptr::null_mut();
        if ConvertSidToStringSidW(tu.User.Sid, &mut s) == 0 || s.is_null() {
            return None;
        }
        let n = (0..).take_while(|&i| *s.add(i) != 0).count();
        let out = String::from_utf16_lossy(std::slice::from_raw_parts(s, n));
        LocalFree(s as _);
        Some(out)
    }
}

/// Démarrage en administrateur pour CET exe : (actif, la tâche lance un autre exe — exe déplacé ou
/// autre version gardée ailleurs : à mettre à jour).
pub fn admin_start_state() -> (bool, bool) {
    if !admin_task_exists() {
        return (false, false);
    }
    let moved = admin_task_other().is_some();
    (!moved, moved)
}

/// La tâche « lancer en administrateur » existe-t-elle ? Lu dans le registre (rapide) ; si Windows en
/// refuse l'accès, on demande à schtasks.
pub fn admin_task_exists() -> bool {
    use windows_sys::Win32::System::Registry::{RegCloseKey, RegOpenKeyExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ};
    let path: Vec<u16> = format!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Schedule\\TaskCache\\Tree\\{ADMIN_TASK}")
        .encode_utf16()
        .chain([0])
        .collect();
    let mut k: HKEY = std::ptr::null_mut();
    match unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, path.as_ptr(), 0, KEY_READ, &mut k) } {
        0 => {
            unsafe { RegCloseKey(k) };
            true
        }
        2 => false, // ERROR_FILE_NOT_FOUND
        _ => hidden(Command::new("schtasks").args(["/Query", "/TN", ADMIN_TASK])),
    }
}

/// Programme que lance la tâche « en administrateur », lu dans le Planificateur de tâches. None si la
/// tâche n'existe pas ou ne peut pas être lue.
pub fn admin_task_target() -> Option<String> {
    // dans un fil à part : COM y est préparé à notre façon, sans gêner la fenêtre qui appelle
    std::thread::spawn(|| unsafe {
        use windows::{
            core::{Interface, BSTR},
            Win32::System::{Com::*, TaskScheduler::*, Variant::VARIANT},
        };
        let init = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let read = || -> windows::core::Result<String> {
            let svc: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
            let none = VARIANT::default();
            svc.Connect(&none, &none, &none, &none)?;
            let task = svc.GetFolder(&BSTR::from("\\"))?.GetTask(&BSTR::from(ADMIN_TASK))?;
            let exec: IExecAction = task.Definition()?.Actions()?.get_Item(1)?.cast()?;
            let mut path = BSTR::new();
            exec.Path(&mut path)?;
            Ok(path.to_string())
        };
        let r = read().ok();
        if init {
            CoUninitialize();
        }
        r
    })
    .join()
    .ok()
    .flatten()
}

/// Si la tâche « en administrateur » lance un AUTRE exe que celui-ci (version portable déplacée, ou
/// nouvelle version téléchargée ailleurs), son chemin. None si c'est bien celui-ci, ou si on ne sait pas.
pub fn admin_task_other() -> Option<String> {
    let target = admin_task_target()?;
    let target = target.trim().trim_matches('"').to_string();
    let me = self_exe()?;
    let norm = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().to_lowercase();
    (norm(Path::new(&target)) != norm(&me)).then_some(target)
}

/// Lance un programme en administrateur, fenêtre cachée, et attend qu'il finisse. Windows demande
/// une confirmation (UAC) ; Err si elle est refusée. Bloquant : à appeler hors du fil de l'interface.
fn run_elevated(file: &str, params: &str) -> Result<u32, String> {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE},
        UI::{
            Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW},
            WindowsAndMessaging::SW_HIDE,
        },
    };
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (verb, file, params) = (w("runas"), w(file), w(params));
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = params.as_ptr();
        info.nShow = SW_HIDE;
        if ShellExecuteExW(&mut info) == 0 || info.hProcess.is_null() {
            return Err("cancelled".into()); // confirmation refusée, ou lancement impossible
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 1u32;
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
        Ok(code)
    }
}

/// Active ou désactive le démarrage en administrateur. Activé : une tâche planifiée lance Shirokap en
/// administrateur à l'ouverture de session (sans confirmation à chaque fois) et remplace la clé « Run ».
/// Désactivé : la tâche est retirée et la clé « Run » remise. Windows demande une confirmation.
pub fn set_admin_start(on: bool) -> Result<(), String> {
    if !on {
        let code = run_elevated("schtasks", &format!("/Delete /TN {ADMIN_TASK} /F"))?;
        if code != 0 {
            return Err(format!("schtasks /Delete exited with {code}"));
        }
        set_run_key(true);
        return Ok(());
    }
    let exe = self_exe().ok_or("exe not found")?.display().to_string();
    let user = user_sid().unwrap_or_else(|| format!("{}\\{}", std::env::var("USERDOMAIN").unwrap_or_default(), std::env::var("USERNAME").unwrap_or_default()));
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    // réglages complets : sinon Windows arrêterait Shirokap après 3 jours, ou ne le lancerait pas sur batterie
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Shirokap (administrator start)</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <IdleSettings><StopOnIdleEnd>false</StopOnIdleEnd><RestartOnIdle>false</RestartOnIdle></IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>{exe}</Command><Arguments>{arg}</Arguments></Exec></Actions>
</Task>
"#,
        user = esc(&user),
        exe = esc(&exe),
        arg = ELEVATED_ARG,
    );
    // schtasks lit le XML en UTF-16 avec BOM
    let path = std::env::temp_dir().join("shirokap-admin-task.xml");
    let mut bytes = vec![0xFF, 0xFE];
    for u in xml.encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    fs::write(&path, bytes).map_err(|e| e.to_string())?;
    let r = run_elevated("schtasks", &format!("/Create /TN {ADMIN_TASK} /XML \"{}\" /F", path.display()));
    let _ = fs::remove_file(&path);
    let code = r?;
    if code != 0 {
        return Err(format!("schtasks /Create exited with {code}"));
    }
    set_run_key(false); // la tâche s'occupe du démarrage : pas de second lancement
    Ok(())
}

/// Relance Shirokap en administrateur par la tâche planifiée (sans confirmation). L'appelant quitte
/// ensuite : le nouveau Shirokap attend que l'ancien se soit arrêté.
pub fn restart_elevated() -> bool {
    hidden(Command::new("schtasks").args(["/Run", "/TN", ADMIN_TASK]))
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
    // virgules et points-virgules, chinois compris
    list.split([',', ';', '，', '；', '、'])
        .map(|s| s.trim().to_lowercase())
        .any(|s| !s.is_empty() && t.contains(&s))
}

pub fn copy_text(s: &str) {
    if let Ok(mut cb) = arboard::Clipboard::new() {
        let _ = cb.set_text(s.to_string());
    }
}

/// Un GIF (animé) : on le copie comme fichier, pour qu'il reste animé une fois collé.
pub fn is_gif(p: &Path) -> bool {
    p.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("gif"))
}

/// Une vidéo (clip ou enregistrement) : copiée comme fichier, lue par les décodeurs de Windows.
pub fn is_video(p: &Path) -> bool {
    p.extension().and_then(|x| x.to_str()).is_some_and(|x| ["mp4", "m4v", "mov"].iter().any(|v| x.eq_ignore_ascii_case(v)))
}

pub use crate::kinds::{is_clip, mark_clip};

pub fn copy_last(cfg: &Config) {
    if let Some(it) = list_items(&cfg.save_dir).first() {
        if is_gif(&it.path) || is_video(&it.path) {
            copy_files(std::slice::from_ref(&it.path));
        } else if let Ok(i) = image::open(&it.path) {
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
        // l'âge depuis son arrivée dans le dossier : un fichier importé garde sa date d'origine, il ne doit pas
        // partir dès le lendemain
        let here = fs::metadata(&it.path).and_then(|m| m.created()).map_or(it.modified, |c| c.max(it.modified));
        let old = now.duration_since(here).map(|d| d > limit).unwrap_or(false);
        if old && !favs.contains(&it.path) && trash::delete(&it.path).is_ok() {
            let _ = fs::remove_file(thumb_path(&it.path));
        }
    }
}

// ---------- fichiers dans le presse-papiers, état de la galerie ----------
/// Place sur le disque d'un dossier ou d'un fichier, en octets : (libre, totale). S'il n'existe pas
/// encore, c'est le premier dossier existant au-dessus qui répond.
pub fn disk_space(path: &Path) -> Option<(u64, u64)> {
    use std::os::windows::ffi::OsStrExt;
    let dir = path.ancestors().find(|p| p.is_dir())?;
    let w: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    let (mut free, mut total) = (0u64, 0u64);
    let ok = unsafe { windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(w.as_ptr(), &mut free, &mut total, std::ptr::null_mut()) };
    (ok != 0 && total > 0).then_some((free, total))
}

/// Moins de 5 Go libres : le disque est presque plein.
pub fn disk_low(free: u64) -> bool {
    free < 5 << 30
}

/// Moins de 1 Go libre : un enregistrement s'arrête, pour ne pas remplir le disque.
pub fn disk_full(free: u64) -> bool {
    free < 1 << 30
}

/// Taille d'un disque, comptée comme l'explorateur de Windows (« 931 Go », « 1,81 To »).
pub fn disk_size(b: u64) -> String {
    let [_, mo, go] = crate::i18n::size_units();
    let to = if go == "Go" { "To" } else { "TB" };
    let mut v = b as f64 / (1u64 << 20) as f64;
    let mut unit = mo;
    for next in [go, to] {
        if v < 1000.0 {
            break;
        }
        v /= 1024.0;
        unit = next;
    }
    // trois chiffres, sans arrondir au-dessus
    let dec = if v >= 100.0 { 0 } else if v >= 10.0 { 1 } else { 2 };
    let p = 10f64.powi(dec);
    let s = format!("{:.*} {unit}", dec as usize, (v * p).floor() / p);
    if crate::i18n::decimal_comma() {
        s.replacen('.', ",", 1)
    } else {
        s
    }
}

/// Place des FICHIERS dans le presse-papiers (Ctrl+V dans l'Explorateur, un mail…).
pub fn copy_files(paths: &[PathBuf]) {
    if let Ok(mut cb) = arboard::Clipboard::new() {
        let _ = cb.set().file_list(paths);
    }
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
    pub kind: u8,              // onglet de la galerie : 0 tout, 1 photos, 2 GIF, 3 vidéos, 4 clips
    pub home: bool,            // page « Galerie » ouverte (plutôt qu'un onglet)
    pub gallery_open: bool,    // onglets de la galerie dépliés dans le menu latéral
    pub old_log_kept: bool,    // « Garder » choisi pour un vieux journal d'OBS trop gros : ne plus demander
}
impl Default for UiState {
    fn default() -> Self {
        Self { thumb_w: 250.0, sort: 0, favs_only: false, sidebar: true, welcomed: false, slide_new_first: false, kind: 0, home: false, gallery_open: true, old_log_kept: false }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_never_floods() {
        let t0 = std::time::Instant::now();
        let mut f = Flood { since: None, lines: 0 };
        let written = (0..5000).filter(|_| f.allow(t0).is_some()).count();
        assert_eq!(written, Flood::MAX as usize);
        // la minute suivante, ça repart
        assert_eq!(f.allow(t0 + std::time::Duration::from_secs(61)), Some(false));
        // la dernière ligne permise est annoncée une seule fois
        let mut f = Flood { since: None, lines: 0 };
        assert_eq!((0..5000).filter(|_| f.allow(t0) == Some(true)).count(), 1);
    }

    #[test]
    fn disks_read_like_in_windows() {
        let digits = |b: u64| disk_size(b).replace(',', ".").split(' ').next().unwrap().to_string();
        assert_eq!(digits(1_000_204_886_016), "931");
        assert_eq!(digits(2_000_398_934_016), "1.81");
        assert_eq!(digits(53_800_000_000), "50.1");
        assert_eq!(digits(4_000_000_000), "3.72");
        assert_eq!(digits(300 << 20), "300");
        assert!(disk_low(4_000_000_000) && !disk_low(6_000_000_000));
        assert!(disk_full(1_000_000_000) && !disk_full(1_200_000_000));
    }

    #[test]
    fn work_files_are_ours() {
        assert_eq!(work_owner(".shirokap-export-17948-0.part"), Some(17948));
        assert_eq!(work_owner(".shirokap-gif-42.part"), Some(42));
        assert_eq!(work_owner(".shirokap-import-42.part"), Some(42));
        assert_eq!(work_owner(".import-42.part"), Some(42));
        // rien d'autre n'est touché : téléchargement d'un navigateur, vidéo en cours, original gardé
        for n in ["photo.png.part", "export-12.part", ".shirokap-export-12.mp4", ".shirokap-rec-20261222.mp4", ".shirokap~orig-12-a.mp4", ".shirokap-export-.part", ".shirokap-export-abc.part"] {
            assert_eq!(work_owner(n), None, "{n}");
        }
        assert_eq!(work_owner(&work_file(Path::new("a/b.gif"), "gif").file_name().unwrap().to_string_lossy()), Some(std::process::id()));
    }

    #[test]
    fn user_name_is_hidden() {
        for (a, b) in [
            (r"saved C:\Users\Alex\Pictures\a.png (12 ms)", r"saved C:\Users\***\Pictures\a.png (12 ms)"),
            ("path: C:/Users/Alex/AppData, d:/x", "path: C:/Users/***/AppData, d:/x"),
            (r#""C:\\Users\\Alex Martin\\a" "C:\Users\ALEXMA~1""#, r#""C:\\Users\\***\\a" "C:\Users\***""#),
            ("c:\\users\\alex\r\nAlex plays D:\\ALEX\\clips\\Alexandria.mp4\n", "c:\\users\\***\r\nAlex plays D:\\***\\clips\\Alexandria.mp4\n"),
            ("no path, 3/4, 60 fps\n", "no path, 3/4, 60 fps\n"),
        ] {
            assert_eq!(hide_user(a, "Alex"), b);
        }
        assert_eq!(hide_user(r"E:\\a\b", ""), r"E:\\a\b");
    }
}

//! Palette de commandes (Ctrl+K) : on tape quelques lettres pour aller quelque part ou lancer une action
//! (onglets, rubriques et réglages des paramètres, thèmes, dossiers, tri, captures…), puis Entrée.
//! À l'ouverture, les dernières commandes lancées viennent en premier.
use super::*;

/// Ce que fait une commande de la palette.
#[derive(Clone)]
pub(super) enum Cmd {
    Tab(Tab),
    Home,
    Kind(u8),
    Cat(SetCat),
    /// un réglage : sa rubrique, et le titre de sa ligne (clé française)
    Setting(SetCat, &'static str),
    Theme(&'static str),
    AccentAuto,
    Folder(String),
    FavsOnly,
    SortBy(Sort),
    Refresh,
    SelectAll,
    OpenFolder,
    Import,
    Fullscreen,
    Sidebar,
    Open(usize),
    /// la plus récente des captures d'un type (1 photo, 2 GIF, 3 vidéo, 4 clip) : l'ouvrir (0), la
    /// modifier (1), la copier (2), l'afficher dans son dossier (3), l'épingler à l'écran (4), l'ajouter
    /// aux favoris ou l'en retirer (5), la mettre à la corbeille, après confirmation (6), copier son
    /// chemin (7)
    Latest(u8, u8),
    /// une commande du tray (réglages de la vidéo, raccourcis suspendus…)
    Daemon(&'static str),
    ExportConfig,
    ImportConfig,
    Source,
    /// diaporama des captures affichées, depuis la première
    Slideshow,
    /// enlever les filtres (type, favoris, dossier, recherche)
    ShowAll,
    OpenLog,
    ConfigFolder,
}

pub(super) struct CmdPalette {
    query: String,
    sel: usize,
    opened: Instant,
    focus: bool, // donner le focus au champ de saisie à l'ouverture
    /// faire défiler la liste jusqu'à la commande choisie : seulement quand elle a changé au clavier ou
    /// avec le texte tapé (pas au survol, ni après avoir fait glisser la barre de défilement)
    scroll_to: bool,
}

impl CmdPalette {
    pub(super) fn new() -> Self {
        Self { query: String::new(), sel: 0, opened: Instant::now(), focus: true, scroll_to: false }
    }
}

/// Une commande de la liste.
#[derive(Clone)]
struct Entry {
    icon: &'static str,
    label: String,
    /// raccourci affiché à droite
    hint: String,
    cmd: Cmd,
    /// groupe (voir `group_title`)
    group: usize,
    /// mots cherchés en plus du libellé (termes techniques, les mêmes dans toutes les langues)
    keys: &'static str,
}

fn entry(icon: &'static str, label: impl Into<String>, hint: &str, cmd: Cmd, group: usize) -> Entry {
    Entry { icon, label: label.into(), hint: hint.to_string(), cmd, group, keys: "" }
}

/// Groupes de la liste, dans l'ordre : par usage.
const RECENT: usize = 0;
const GO: usize = 1;
const SETTING: usize = 2;
const GALLERY: usize = 3;
const DISPLAY: usize = 4;
const FILES: usize = 5;
const GIFS: usize = 6;
const VIDEO: usize = 7;
const CLIPS: usize = 8;
const SYSTEM: usize = 9;

fn group_title(g: usize) -> &'static str {
    match g {
        RECENT => tr("Récents"),
        GO => tr("Aller à"),
        SETTING => tr("Réglages"),
        GALLERY => tr("Galerie"),
        DISPLAY => tr("Affichage"),
        FILES => tr("Captures"),
        GIFS => "GIF",
        VIDEO => tr("Vidéos"),
        CLIPS => tr("Clips"),
        _ => tr("Système"),
    }
}

/// Dernières commandes lancées gardées (les plus récentes d'abord), et combien sont montrées.
const RECENT_KEEP: usize = 20;
const RECENT_SHOWN: usize = 5;

fn recent_path() -> PathBuf {
    data_local_dir().join("palette_recent.txt")
}

/// Oublie les dernières commandes lancées (réglage désactivé), aussi sur le disque.
pub(super) fn forget_recent(recent: &mut Vec<String>) {
    recent.clear();
    let _ = std::fs::remove_file(recent_path());
}

/// Les dernières commandes lancées (une clé par ligne), gardées d'une ouverture de la galerie à l'autre.
pub(super) fn load_recent() -> Vec<String> {
    std::fs::read_to_string(recent_path()).map(|t| t.lines().filter(|l| !l.is_empty()).map(str::to_string).collect()).unwrap_or_default()
}

/// Libellés des commandes sur la plus récente des captures d'un type : ouvrir, modifier, copier,
/// afficher dans son dossier, épingler, ajouter aux favoris, retirer des favoris, copier le chemin,
/// mettre à la corbeille (clés françaises).
const LATEST_PHOTO: [&str; 9] = [
    "Ouvrir la dernière capture",
    "Modifier la dernière capture",
    "Copier la dernière capture",
    "Afficher la dernière capture dans son dossier",
    "Épingler la dernière capture à l'écran",
    "Ajouter la dernière capture aux favoris",
    "Retirer la dernière capture des favoris",
    "Copier le chemin de la dernière capture",
    "Mettre la dernière capture à la corbeille",
];
const LATEST_GIF: [&str; 9] = [
    "Ouvrir le dernier GIF",
    "Modifier le dernier GIF",
    "Copier le dernier GIF",
    "Afficher le dernier GIF dans son dossier",
    "Épingler le dernier GIF à l'écran",
    "Ajouter le dernier GIF aux favoris",
    "Retirer le dernier GIF des favoris",
    "Copier le chemin du dernier GIF",
    "Mettre le dernier GIF à la corbeille",
];
const LATEST_VIDEO: [&str; 9] = [
    "Ouvrir la dernière vidéo",
    "Modifier la dernière vidéo",
    "Copier la dernière vidéo",
    "Afficher la dernière vidéo dans son dossier",
    "",
    "Ajouter la dernière vidéo aux favoris",
    "Retirer la dernière vidéo des favoris",
    "Copier le chemin de la dernière vidéo",
    "Mettre la dernière vidéo à la corbeille",
];
const LATEST_CLIP: [&str; 9] = [
    "Ouvrir le dernier clip",
    "Modifier le dernier clip",
    "Copier le dernier clip",
    "Afficher le dernier clip dans son dossier",
    "",
    "Ajouter le dernier clip aux favoris",
    "Retirer le dernier clip des favoris",
    "Copier le chemin du dernier clip",
    "Mettre le dernier clip à la corbeille",
];

/// Rubriques des paramètres : icône et nom (comme dans la liste à gauche).
fn cat_info(c: SetCat) -> (&'static str, &'static str) {
    match c {
        SetCat::Quick => (icons::SLIDERS, tr("Réglages rapides")),
        SetCat::Shortcuts => (icons::KEYBOARD, tr("Raccourcis")),
        SetCat::Capture => (icons::CAMERA, tr("Capture")),
        SetCat::Video => (icons::VIDEO, tr("Vidéo")),
        SetCat::Files => (icons::FOLDER, tr("Fichiers")),
        SetCat::Look => (icons::PALETTE, tr("Apparence")),
        SetCat::Privacy => (icons::SHIELD, tr("Confidentialité")),
        SetCat::System => (icons::SYSTEM, tr("Système")),
    }
}

/// Tous les réglages qu'on peut chercher : rubrique, groupe, titre de la ligne (clés françaises,
/// comme sur les pages), et des mots en plus.
const SETTINGS: &[(SetCat, &str, &str, &str)] = &[
    (SetCat::Shortcuts, "Capture", "Capture", "hotkey"),
    (SetCat::Shortcuts, "Capture", "Zone (sélection)", "hotkey"),
    (SetCat::Shortcuts, "Capture", "Fenêtre active", "hotkey"),
    (SetCat::Shortcuts, "Capture", "Dernière zone", "hotkey"),
    (SetCat::Shortcuts, "Capture", "Zone → presse-papiers", "hotkey"),
    (SetCat::Shortcuts, "Capture", "Pipette (couleur)", "hotkey"),
    (SetCat::Shortcuts, "Capture", "Zone → texte (OCR)", "hotkey"),
    (SetCat::Shortcuts, "Capture", "Zone → GIF", "hotkey"),
    (SetCat::Shortcuts, "Vidéo", "Garder un clip", "hotkey replay"),
    (SetCat::Shortcuts, "Vidéo", "Démarrer / arrêter l'enregistrement", "hotkey"),
    (SetCat::Shortcuts, "Application", "Ouvrir la galerie", "hotkey"),
    (SetCat::Capture, "Source", "Écran à capturer", "monitor"),
    (SetCat::Capture, "Source", "Résolution de sortie", "4k 1440p 1080p 720p"),
    (SetCat::Capture, "Source", "Délai avant capture", ""),
    (SetCat::Capture, "Source", "Montrer la souris sur les captures", ""),
    (SetCat::Capture, "Source", "Loupe pendant la sélection", ""),
    (SetCat::Capture, "GIF animé", "Images par seconde", "fps"),
    (SetCat::Capture, "GIF animé", "Montrer la souris", ""),
    (SetCat::Capture, "GIF animé", "Compte à rebours", ""),
    (SetCat::Capture, "GIF animé", "Estimer le poids automatiquement", ""),
    (SetCat::Capture, "Timelapse", "Intervalle", ""),
    (SetCat::Capture, "Après la capture", "Copier dans le presse-papiers", ""),
    (SetCat::Capture, "Après la capture", "Clignotement de l'icône", ""),
    (SetCat::Capture, "Après la capture", "Bip sonore", ""),
    (SetCat::Capture, "Après la capture", "Aperçu flottant", ""),
    (SetCat::Video, "Moteur", "Vidéo activée", ""),
    (SetCat::Video, "Moteur", "Moteur vidéo (OBS)", "obs"),
    (SetCat::Video, "Replay buffer", "Replay buffer", "clip"),
    (SetCat::Video, "Replay buffer", "Durée des clips", ""),
    (SetCat::Video, "Replay buffer", "Mémoire maximale", "ram"),
    (SetCat::Video, "Replay buffer", "Repartir de zéro après un clip", ""),
    (SetCat::Video, "Qualité", "Préréglage", "preset"),
    (SetCat::Video, "Qualité", "Encodeur", "nvenc amf qsv x264 gpu"),
    (SetCat::Video, "Qualité", "Carte graphique", "gpu"),
    (SetCat::Video, "Qualité", "Format", "h264 hevc h265 av1 codec"),
    (SetCat::Video, "Qualité", "Netteté", "bitrate cq"),
    (SetCat::Video, "Qualité", "Images par seconde", "fps"),
    (SetCat::Video, "Qualité", "Résolution", "4k 1440p 1080p 720p"),
    (SetCat::Video, "Capture", "Écran", "monitor"),
    (SetCat::Video, "Capture", "Montrer la souris", ""),
    (SetCat::Video, "Capture", "Couleurs normales en HDR (forcer le SDR)", "hdr sdr colors"),
    (SetCat::Video, "Capture", "Capture de jeu", "game"),
    (SetCat::Video, "Capture", "Étirer le 4:3 en 16:9", ""),
    (SetCat::Video, "Son", "Son du PC", "audio"),
    (SetCat::Video, "Son", "Seulement le son du jeu", "audio game"),
    (SetCat::Video, "Son", "Volume du PC", "audio"),
    (SetCat::Video, "Son", "Micro", "mic"),
    (SetCat::Video, "Son", "Micro utilisé", "mic"),
    (SetCat::Video, "Son", "Volume du micro", "mic"),
    (SetCat::Video, "Son", "Réduction de bruit", "mic noise"),
    (SetCat::Video, "Son", "Pistes séparées", "audio"),
    (SetCat::Video, "Enregistrement vidéo", "Compte à rebours", "countdown"),
    (SetCat::Video, "Enregistrement vidéo", "Arrêt automatique", "auto stop"),
    (SetCat::Video, "Enregistrement vidéo", "Garder le PC éveillé", "sleep"),
    (SetCat::Video, "Après un clip ou un enregistrement", "Aperçu flottant", ""),
    (SetCat::Video, "Après un clip ou un enregistrement", "Notification discrète", ""),
    (SetCat::Video, "Après un clip ou un enregistrement", "Copier le fichier", "clipboard"),
    (SetCat::Video, "Dépannage", "Journal d'OBS", "obs log"),
    (SetCat::Files, "Enregistrement", "Dossier des captures", "folder disk space"),
    (SetCat::Files, "Enregistrement", "Nom des fichiers", ""),
    (SetCat::Files, "Enregistrement", "Format", "png jpg jpeg"),
    (SetCat::Files, "Enregistrement", "Qualité JPEG", "jpg"),
    (SetCat::Files, "Enregistrement", "Compression PNG", ""),
    (SetCat::Files, "Enregistrement", "Un dossier par type", "folders type gif videos clips"),
    (SetCat::Files, "Enregistrement", "Sous-dossiers", ""),
    (SetCat::Files, "Nettoyage automatique", "Supprimer les anciens éléments", ""),
    (SetCat::Files, "Éditeur externe", "Programme d'édition", ""),
    (SetCat::Look, "Thème", "Thème", ""),
    (SetCat::Look, "Thème", "Couleur d'accent", ""),
    (SetCat::Look, "Animations", "Désactiver les animations", "animation perf"),
    (SetCat::Look, "Visionneuse", "Durée de chaque image du diaporama", ""),
    (SetCat::Look, "Visionneuse", "Laisser les GIF aller jusqu'au bout", ""),
    (SetCat::Look, "Galerie", "Page « Galerie »", ""),
    (SetCat::Look, "Galerie", "Commandes récentes dans la palette", "ctrl+k"),
    (SetCat::Look, "Menu de l'icône du tray", "Style du menu", ""),
    (SetCat::Privacy, "Fenêtres à ne jamais capturer", "Mots à surveiller", ""),
    (SetCat::Privacy, "Fenêtres à ne jamais enregistrer/clipper", "Mots à surveiller dans les vidéos", ""),
    (SetCat::Privacy, "Fenêtres à ne jamais enregistrer/clipper", "Couper aussi le son", ""),
    (SetCat::System, "Langue", "Langue de l'interface", ""),
    (SetCat::System, "Démarrage", "Lancer avec Windows", ""),
    (SetCat::System, "Démarrage", "En tant qu'administrateur", "admin"),
    (SetCat::System, "Démarrage", "Ouvrir la fenêtre au lancement", "window launch open"),
    (SetCat::System, "Configuration", "Sauvegarder ou transférer tes réglages", ""),
    (SetCat::System, "Dépannage", "Journal", "log"),
    (SetCat::System, "Dépannage", "Signaler un bug", "issue"),
    (SetCat::System, "À propos", "Nouvelles versions", "update"),
    (SetCat::System, "À propos", "Code source", ""),
    (SetCat::System, "À propos", "Licences", ""),
    (SetCat::System, "Désinstallation", "Désinstaller Shirokap", "uninstall remove"),
];

/// Clé d'une commande, pour se souvenir des dernières lancées (rien pour celles qui changent de sens
/// d'une fois à l'autre).
fn cmd_key(c: &Cmd, items: &[Item]) -> Option<String> {
    Some(match c {
        Cmd::Tab(Tab::Gallery) => "tab:gallery".into(),
        Cmd::Tab(Tab::Stats) => "tab:stats".into(),
        Cmd::Tab(Tab::Settings) => "tab:settings".into(),
        Cmd::Home => "home".into(),
        Cmd::Kind(k) => format!("kind:{k}"),
        Cmd::Cat(c) => format!("cat:{}", *c as u8),
        Cmd::Setting(c, t) => format!("set:{}:{t}", *c as u8),
        Cmd::Theme(k) => format!("theme:{k}"),
        Cmd::AccentAuto => "accent_auto".into(),
        Cmd::Folder(f) => format!("folder:{f}"),
        Cmd::FavsOnly => "favs".into(),
        Cmd::SortBy(s) => format!("sort:{}", *s as u8),
        Cmd::Refresh => "refresh".into(),
        Cmd::SelectAll => "select_all".into(),
        Cmd::OpenFolder => "open_folder".into(),
        Cmd::Import => "import".into(),
        Cmd::Fullscreen => "fullscreen".into(),
        Cmd::Sidebar => "sidebar".into(),
        Cmd::Open(i) => format!("open:{}", items.get(*i)?.path.display()),
        Cmd::Latest(k, a) => format!("latest:{k}:{a}"),
        Cmd::Daemon(c) => format!("daemon:{c}"),
        Cmd::ExportConfig => "export_config".into(),
        Cmd::ImportConfig => "import_config".into(),
        Cmd::Source => "source".into(),
        Cmd::Slideshow => "slideshow".into(),
        Cmd::ShowAll => "show_all".into(),
        Cmd::OpenLog => "open_log".into(),
        Cmd::ConfigFolder => "config_folder".into(),
    })
}

/// Couleur de la tuile d'icône d'une commande.
fn tint(c: &Cmd) -> Color32 {
    match c {
        Cmd::Tab(Tab::Gallery) | Cmd::Home | Cmd::Kind(_) => cat_tint(1),
        Cmd::Tab(Tab::Stats) => cat_tint(4),
        Cmd::Tab(Tab::Settings) => cat_tint(5),
        Cmd::Cat(c) | Cmd::Setting(c, _) => cat_tint(*c as usize),
        Cmd::FavsOnly => col(251, 191, 36),
        Cmd::AccentAuto => cat_tint(3),
        Cmd::Folder(_) => cat_tint(2),
        Cmd::Open(_) | Cmd::Slideshow | Cmd::Latest(1 | 2, _) => cat_tint(1),
        // vidéo : la couleur de la rubrique Vidéo des paramètres
        Cmd::Latest(..) => cat_tint(6),
        Cmd::Daemon(c) if c.starts_with("tog_") || matches!(*c, "clip" | "record") => cat_tint(6),
        Cmd::OpenLog | Cmd::ConfigFolder | Cmd::ExportConfig | Cmd::ImportConfig | Cmd::Source | Cmd::Daemon(_) => cat_tint(5),
        _ => cat_tint(0),
    }
}

/// Petite étiquette de touche dont le bord gauche est en `left_center`. Renvoie sa place.
fn chip_from_left(ui: &egui::Ui, left_center: Pos2, text: &str) -> Rect {
    let w = ui.painter().layout_no_wrap(text.to_owned(), FontId::proportional(11.5), Color32::PLACEHOLDER).size().x + 16.0;
    kbd_chip(ui, left_center + vec2(w, 0.0), text)
}

/// Texte en minuscules et sans accents, pour comparer « parametres » et « Paramètres ».
fn norm(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'í' => 'i',
            'ô' | 'ö' | 'ó' => 'o',
            'ù' | 'û' | 'ü' | 'ú' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            'ß' => 's',
            c => c,
        })
        .collect()
}

impl App {
    /// Toutes les commandes, chacune dans son groupe (sans les captures ni les réglages, qui ne
    /// viennent qu'en tapant).
    fn all_commands(&self) -> Vec<Entry> {
        let mut v: Vec<Entry> = Vec::new();
        // ----- aller à -----
        v.push(entry(icons::GALLERY, tr("Galerie"), "", Cmd::Home, GO));
        for (k, icon, name) in kinds() {
            v.push(entry(icon, format!("{} › {name}", tr("Galerie")), "", Cmd::Kind(k), GO));
        }
        v.push(entry(icons::STATS, tr("Statistiques"), "", Cmd::Tab(Tab::Stats), GO));
        // (« Paramètres » seul ouvrirait les réglages rapides, déjà juste en dessous)
        for c in [SetCat::Quick, SetCat::Shortcuts, SetCat::Capture, SetCat::Video, SetCat::Files, SetCat::Look, SetCat::Privacy, SetCat::System] {
            let (icon, name) = cat_info(c);
            v.push(entry(icon, format!("{} › {name}", tr("Paramètres")), "", Cmd::Cat(c), GO));
        }
        // ----- galerie : ce qu'on y montre -----
        v.push(entry(icons::PLAY, tr("Lancer le diaporama"), "", Cmd::Slideshow, GALLERY));
        v.push(entry(icons::LAYERS, tr("Tout afficher (sans filtre)"), "", Cmd::ShowAll, GALLERY));
        v.push(entry(icons::REFRESH, tr("Actualiser"), "Ctrl+R", Cmd::Refresh, GALLERY));
        v.push(entry(icons::SELECT_ALL, tr("Tout sélectionner"), "Ctrl+A", Cmd::SelectAll, GALLERY));
        v.push(entry(icons::STAR, tr("Afficher seulement les favoris"), "", Cmd::FavsOnly, GALLERY));
        for (s, n) in [(Sort::Newest, tr("Plus récents")), (Sort::Oldest, tr("Plus anciens")), (Sort::Name, tr("Nom")), (Sort::Size, tr("Taille"))] {
            v.push(entry(icons::SORT, format!("{} : {n}", tr("Trier")), "", Cmd::SortBy(s), GALLERY));
        }
        v.push(entry(icons::FOLDER, format!("{} : {}", tr("Dossier"), tr("Tous les dossiers")), "", Cmd::Folder(String::new()), GALLERY));
        let mut folders: Vec<&String> = self.items.iter().map(|i| &i.folder).filter(|f| !f.is_empty()).collect();
        folders.sort();
        folders.dedup();
        for f in folders {
            v.push(entry(icons::FOLDER, format!("{} : {f}", tr("Dossier")), "", Cmd::Folder(f.clone()), GALLERY));
        }
        v.push(entry(icons::IMAGE_PLUS, tr("Importer des fichiers…"), "", Cmd::Import, GALLERY));
        v.push(entry(icons::FOLDER_OPEN, tr("Ouvrir le dossier des captures dans l'Explorateur"), "", Cmd::OpenFolder, GALLERY));
        // ----- affichage -----
        for (key, name) in THEMES.iter() {
            v.push(entry(icons::PALETTE, format!("{} : {}", tr("Thème"), tr(name)), "", Cmd::Theme(key), DISPLAY));
        }
        v.push(entry(icons::SPARKLES, format!("{} : {}", tr("Couleur d'accent"), tr("Auto|accent")), "", Cmd::AccentAuto, DISPLAY));
        v.push(entry(icons::FULLSCREEN, tr("Plein écran"), "F11", Cmd::Fullscreen, DISPLAY));
        v.push(entry(icons::SIDEBAR, tr("Afficher / réduire le menu"), "Ctrl+B", Cmd::Sidebar, DISPLAY));
        // ----- la plus récente des captures de chaque type, puis les réglages de la vidéo -----
        let c = &self.cfg;
        let video_on = c.video && crate::obsrt::installed();
        for (kind, group, t) in [(1u8, FILES, &LATEST_PHOTO), (2, GIFS, &LATEST_GIF), (3, VIDEO, &LATEST_VIDEO), (4, CLIPS, &LATEST_CLIP)] {
            // enregistrer l'écran et garder un clip, comme dans le menu du tray
            if kind == 3 && video_on {
                let label = if crate::vidcfg::state().rec_since.is_some() { tr("Arrêter l'enregistrement") } else { tr("Démarrer l'enregistrement") };
                v.push(entry(icons::RECORD, label, &c.hotkey_record, Cmd::Daemon("record"), VIDEO));
                if c.video_buffer {
                    v.push(entry(icons::CLIP, tr("Garder un clip"), &c.hotkey_clip, Cmd::Daemon("clip"), VIDEO));
                }
            }
            if let Some(i) = self.latest(kind) {
                let fav = self.favs.contains(&self.items[i].path);
                let mut push = |icon, key: &'static str, a: u8| v.push(entry(icon, tr(key), "", Cmd::Latest(kind, a), group));
                push(icons::EXTERNAL, t[0], 0);
                push(icons::ANNOTATE, t[1], 1);
                push(icons::COPY, t[2], 2);
                push(icons::FOLDER_OPEN, t[3], 3);
                // (pas d'épinglage pour une vidéo, comme dans la visionneuse)
                if kind <= 2 {
                    push(icons::PIN, t[4], 4);
                }
                push(icons::STAR, if fav { t[6] } else { t[5] }, 5);
                push(icons::LINK, t[7], 7);
                push(icons::TRASH, t[8], 6);
            }
            // les réglages de la vidéo, appliqués tout de suite (comme dans le menu du tray)
            if kind == 3 && crate::obsrt::installed() {
                let tog = |on: bool, yes: &'static str, no: &'static str| tr(if on { no } else { yes });
                v.push(entry(icons::VIDEO, tog(c.video, "Activer la vidéo", "Désactiver la vidéo"), "", Cmd::Daemon("tog_video"), VIDEO));
                if video_on {
                    v.push(entry(icons::MEMORY, tog(c.video_buffer, "Activer le replay buffer", "Désactiver le replay buffer"), "", Cmd::Daemon("tog_buffer"), VIDEO));
                    v.push(entry(icons::MIC, tog(c.video_mic, "Activer le micro", "Couper le micro"), "", Cmd::Daemon("tog_mic"), VIDEO));
                    v.push(entry(icons::PREVIEW, tog(c.video_preview, "Activer l'aperçu flottant des vidéos", "Désactiver l'aperçu flottant des vidéos"), "", Cmd::Daemon("tog_vpreview"), VIDEO));
                    v.push(entry(icons::BELL, tog(c.video_notify, "Activer la notification discrète", "Désactiver la notification discrète"), "", Cmd::Daemon("tog_vnotify"), VIDEO));
                }
            }
        }
        // ----- système -----
        v.push(entry(icons::PAUSE, tr("Suspendre / reprendre les raccourcis"), "", Cmd::Daemon("pause"), SYSTEM));
        v.push(entry(icons::EXPORT, tr("Exporter mes réglages…"), "", Cmd::ExportConfig, SYSTEM));
        v.push(entry(icons::FOLDER_OPEN, tr("Importer mes réglages…"), "", Cmd::ImportConfig, SYSTEM));
        v.push(entry(icons::FOLDER_COG, tr("Ouvrir le dossier des réglages de Shirokap"), "", Cmd::ConfigFolder, SYSTEM));
        v.push(entry(icons::BUG, tr("Ouvrir le journal"), "", Cmd::OpenLog, SYSTEM));
        v.push(entry(icons::BUG, tr("Ouvrir le dossier des journaux"), "", Cmd::Daemon("logs_dir"), SYSTEM));
        v.push(entry(icons::EXTERNAL, tr("Code source (GitHub)"), "", Cmd::Source, SYSTEM));
        v.push(entry(icons::POWER, tr("Quitter Shirokap"), "", Cmd::Daemon("quit"), SYSTEM));
        v
    }

    /// La plus récente des captures d'un type (`kind` : 1 photo, 2 GIF, 3 vidéo, 4 clip), quel que soit
    /// le tri choisi (indice dans `items`).
    fn latest(&self, kind: u8) -> Option<usize> {
        self.items.iter().enumerate().filter(|(_, it)| kind_of(&it.path) == kind).max_by_key(|(_, it)| it.modified).map(|(i, _)| i)
    }

    /// Ouvre la capture `i` dans la visionneuse : dans l'onglet où elle se trouve si celui affiché ne
    /// la montre pas (une vidéo depuis « Photos »…), sans filtre ni recherche.
    fn open_item(&mut self, i: usize) {
        let Some(it) = self.items.get(i) else { return };
        let k = kind_of(&it.path);
        self.tab = Tab::Gallery;
        self.home = false;
        if self.kind != 0 && self.kind != k {
            self.kind = k;
        }
        self.search.clear();
        self.folder.clear();
        self.favs_only = false;
        self.sel.clear();
        self.editor = None;
        self.view = Some(i);
        self.view_dir = 0.0;
    }

    /// Chaque réglage des paramètres : « Rubrique › Groupe › Réglage ».
    fn setting_commands(&self) -> Vec<Entry> {
        SETTINGS
            .iter()
            .map(|&(cat, grp, title, keys)| {
                let (icon, name) = cat_info(cat);
                let label = if grp == title { format!("{name} › {}", tr(title)) } else { format!("{name} › {} › {}", tr(grp), tr(title)) };
                Entry { keys, ..entry(icon, label, "", Cmd::Setting(cat, title), SETTING) }
            })
            .collect()
    }

    /// Commande d'ouverture d'une capture.
    fn open_command(&self, i: usize) -> Entry {
        entry(icons::IMAGE, format!("{} : {}", tr("Ouvrir"), file_name(&self.items[i].path)), "", Cmd::Open(i), FILES)
    }

    /// Les commandes montrées pour ce texte tapé, dans l'ordre de la liste. Rien de tapé : les
    /// dernières lancées d'abord (« Récents »), puis les autres par groupe. Sinon : celles dont le
    /// libellé contient tous les mots tapés, par groupe, celles qui commencent par le texte d'abord,
    /// avec les réglages et les captures qui correspondent.
    fn commands(&self, q: &str) -> Vec<Entry> {
        let qn = norm(q);
        let words: Vec<&str> = qn.split_whitespace().collect();
        if words.is_empty() {
            let all = self.all_commands();
            let mut out: Vec<Entry> = Vec::new();
            let mut taken: Vec<String> = Vec::new();
            // (« Récents » désactivé dans les paramètres : la liste est vide)
            let recent: &[String] = if self.cfg.palette_recent { &self.recent } else { &[] };
            for k in recent {
                if out.len() == RECENT_SHOWN {
                    break;
                }
                let found = if let Some(path) = k.strip_prefix("open:") {
                    self.items.iter().position(|it| it.path.display().to_string() == path).map(|i| self.open_command(i))
                } else if k.starts_with("set:") {
                    self.setting_commands().into_iter().find(|e| cmd_key(&e.cmd, &self.items).as_deref() == Some(k.as_str()))
                } else {
                    all.iter().find(|e| cmd_key(&e.cmd, &self.items).as_deref() == Some(k.as_str())).cloned()
                };
                if let Some(e) = found {
                    taken.push(k.clone());
                    out.push(Entry { group: RECENT, ..e });
                }
            }
            out.extend(all.into_iter().filter(|e| !cmd_key(&e.cmd, &self.items).is_some_and(|k| taken.contains(&k))));
            return out;
        }
        let mut cands = self.all_commands();
        cands.extend(self.setting_commands());
        let mut out: Vec<(usize, Entry)> = cands
            .into_iter()
            .filter_map(|e| {
                let l = norm(&e.label);
                let hay = if e.keys.is_empty() { l.clone() } else { format!("{l} {}", e.keys) };
                if words.iter().all(|w| hay.contains(w)) {
                    let rank = if l.split(|ch: char| !ch.is_alphanumeric()).any(|part| part.starts_with(words[0])) { 0 } else { 1 };
                    Some((rank, e))
                } else {
                    None
                }
            })
            .collect();
        // par groupe, et dans chaque groupe les libellés qui commencent par le texte tapé d'abord
        out.sort_by_key(|x| (x.1.group, x.0));
        let mut out: Vec<Entry> = out.into_iter().map(|x| x.1).collect();
        // captures dont le nom correspond (6 au plus)
        let mut n = 0;
        for (i, it) in self.items.iter().enumerate() {
            if words.iter().all(|w| norm(&file_name(&it.path)).contains(w)) {
                out.push(self.open_command(i));
                n += 1;
                if n == 6 {
                    break;
                }
            }
        }
        out
    }

    /// Note la commande lancée en tête des récentes (gardées sur le disque).
    fn remember(&mut self, c: &Cmd) {
        if !self.cfg.palette_recent {
            return;
        }
        let Some(k) = cmd_key(c, &self.items) else { return };
        self.recent.retain(|r| *r != k);
        self.recent.insert(0, k);
        self.recent.truncate(RECENT_KEEP);
        let _ = std::fs::write(recent_path(), self.recent.join("\n"));
    }

    /// Écrit un seul réglage dans la configuration enregistrée, sans enregistrer les autres modifications en cours.
    pub(super) fn save_one(&mut self, f: impl Fn(&mut Config)) {
        f(&mut self.cfg);
        let mut disk = Config::load();
        f(&mut disk);
        disk.save();
        if let Ok(mut base) = toml::from_str::<Config>(&self.saved) {
            f(&mut base);
            self.saved = toml::to_string(&base).unwrap_or_default();
        }
    }

    fn run_cmd(&mut self, ctx: &egui::Context, c: Cmd) {
        self.remember(&c);
        match c {
            Cmd::Tab(t) => {
                self.view = None;
                self.tab = t;
                // les paramètres s'ouvrent sur les réglages rapides
                if t == Tab::Settings {
                    self.set_cat = SetCat::Quick;
                }
            }
            Cmd::Kind(k) => self.pick_kind(k),
            Cmd::Home => {
                self.view = None;
                self.open_home();
            }
            Cmd::Cat(c) => {
                self.view = None;
                self.tab = Tab::Settings;
                self.set_cat = c;
            }
            // un réglage : sa rubrique, où sa ligne s'illumine
            Cmd::Setting(c, title) => {
                self.view = None;
                self.tab = Tab::Settings;
                self.set_cat = c;
                flash_row(ctx, tr(title));
            }
            Cmd::Theme(k) => self.save_one(|c| c.theme = k.to_string()),
            Cmd::AccentAuto => self.save_one(|c| c.accent_auto = true),
            Cmd::Folder(f) => {
                self.tab = Tab::Gallery;
                self.view = None;
                self.folder = f;
            }
            Cmd::FavsOnly => {
                self.tab = Tab::Gallery;
                self.view = None;
                self.favs_only = !self.favs_only;
            }
            Cmd::SortBy(s) => {
                self.tab = Tab::Gallery;
                self.sort = s;
            }
            Cmd::Refresh => self.items = list_items(&self.cfg.save_dir),
            Cmd::SelectAll => {
                self.tab = Tab::Gallery;
                self.view = None;
                self.sel = self.visible().iter().map(|&i| self.items[i].path.clone()).collect();
            }
            Cmd::Import => {
                self.tab = Tab::Gallery;
                self.pick_import(ctx);
            }
            Cmd::OpenFolder => {
                let _ = std::fs::create_dir_all(&self.cfg.save_dir);
                let _ = Command::new("explorer").arg(&self.cfg.save_dir).spawn();
            }
            Cmd::Fullscreen => self.toggle_fullscreen(ctx),
            Cmd::Sidebar => self.sidebar_open = !self.sidebar_open,
            Cmd::Open(i) => self.open_item(i),
            Cmd::Latest(kind, a) => {
                let Some(i) = self.latest(kind) else { return };
                let path = self.items[i].path.clone();
                match a {
                    0 => self.open_item(i),
                    1 => {
                        self.tab = Tab::Gallery;
                        self.vplay = None; // la vidéo de la visionneuse s'arrête (l'éditeur a son lecteur)
                        self.editor = editor::Bench::open(ctx, &path);
                    }
                    2 => {
                        // comme « Copier » dans la visionneuse : l'image, ou le fichier d'un GIF ou d'une vidéo
                        if is_video(&path) {
                            copy_files(std::slice::from_ref(&path));
                            self.status = ic(icons::COPY, tr("Vidéo copiée : Ctrl+V dans une discussion, un mail, l'Explorateur…"));
                        } else if is_gif(&path) {
                            copy_files(std::slice::from_ref(&path));
                            self.status = ic(icons::COPY, tr("GIF copié : Ctrl+V dans une discussion, un mail, l'Explorateur…"));
                        } else if let Ok(img) = image::open(&path) {
                            copy_to_clipboard(&img.to_rgba8());
                            self.status = ic(icons::COPY, tr("Image copiée dans le presse-papiers"));
                        }
                    }
                    3 => {
                        let _ = Command::new("explorer").arg("/select,").arg(&path).spawn();
                    }
                    4 => {
                        let s = path.display().to_string();
                        let _ = spawn_self(&["--pin", s.as_str()]);
                    }
                    5 => self.toggle_fav(path),
                    // la même confirmation que dans la galerie (puis « Annuler » dans la notification)
                    6 => self.confirm_trash = Some(vec![path]),
                    _ => {
                        copy_text(&path.display().to_string());
                        self.status = ic(icons::LINK, tr("Chemin copié"));
                    }
                }
            }
            Cmd::Daemon(c) => {
                send_to_daemon(c);
            }
            Cmd::ExportConfig => {
                if let Some(p) = rfd::FileDialog::new().set_file_name("shirokap-config.toml").save_file() {
                    let _ = std::fs::write(p, toml::to_string_pretty(&self.cfg).unwrap_or_default());
                }
            }
            Cmd::ImportConfig => {
                if self.import_config() {
                    // rien n'est appliqué avant « Enregistrer » : les paramètres, avec leur pilule en bas
                    self.view = None;
                    self.tab = Tab::Settings;
                    self.set_cat = SetCat::Quick;
                }
            }
            Cmd::Source => {
                let _ = Command::new("explorer").arg(super::settings::REPO_URL).spawn();
            }
            Cmd::Slideshow => {
                self.tab = Tab::Gallery;
                self.home = false;
                if let Some(&first) = self.visible().first() {
                    self.view = Some(first);
                    self.view_dir = 0.0;
                    self.slideshow = true;
                    self.slide_at = Instant::now();
                    self.status = ic(icons::PLAY, &trf("Diaporama : {0}", &[&self.slide_label()]));
                }
            }
            Cmd::ShowAll => {
                self.favs_only = false;
                self.folder.clear();
                self.search.clear();
                self.pick_kind(0);
            }
            Cmd::OpenLog => {
                // journal absent (vidé ou sauvegardé) : on le crée vide, sinon le Bloc-notes demande
                let _ = std::fs::create_dir_all(log_dir());
                let _ = std::fs::OpenOptions::new().create(true).append(true).open(log_path());
                let _ = Command::new("notepad").arg(log_path()).spawn();
            }
            Cmd::ConfigFolder => {
                if let Some(d) = config_path().parent() {
                    let _ = std::fs::create_dir_all(d);
                    let _ = Command::new("explorer").arg(d).spawn();
                }
            }
        }
    }

    /// Clavier de la palette, à traiter en début d'image (avant les autres raccourcis) :
    /// Ctrl+K ouvre / ferme, ↑ ↓ choisissent, Entrée lance, Échap ferme.
    pub(super) fn palette_keys(&mut self, ctx: &egui::Context) -> Option<Cmd> {
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::K)) {
            self.cmd = if self.cmd.is_some() { None } else { Some(CmdPalette::new()) };
        }
        let q = self.cmd.as_ref()?.query.clone();
        let n = self.commands(&q).len();
        let (up, down, enter, esc) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, Key::Enter),
                i.consume_key(egui::Modifiers::NONE, Key::Escape),
            )
        });
        let p = self.cmd.as_mut()?;
        if esc {
            self.cmd = None;
            return None;
        }
        if n > 0 {
            if down {
                p.sel = (p.sel + 1) % n;
                p.scroll_to = true;
            }
            if up {
                p.sel = (p.sel + n - 1) % n;
                p.scroll_to = true;
            }
        }
        if enter && n > 0 {
            let sel = p.sel.min(n - 1);
            let c = self.commands(&q).swap_remove(sel).cmd;
            self.cmd = None;
            return Some(c);
        }
        None
    }

    /// Dessin de la palette (par-dessus tout) : un champ de recherche, puis les commandes par groupes.
    pub(super) fn palette_ui(&mut self, ctx: &egui::Context) {
        let opened = match &self.cmd {
            Some(p) => p.opened,
            None => return,
        };
        let k = ease_out(crate::motion::k(opened, 0.22));
        if k < 1.0 {
            ctx.request_repaint();
        }
        let screen = ctx.screen_rect();
        let mut chosen: Option<Cmd> = None;
        let mut close = false;
        egui::Area::new(egui::Id::new("cmd_palette")).order(egui::Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
            // fond assombri : un clic dessus ferme la palette
            let (_, dim) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha((120.0 * k) as u8));
            if dim.clicked() {
                close = true;
            }
            let w = 640.0_f32.min(screen.width() - 32.0);
            let top = screen.min.y + screen.height() * 0.12 + 16.0 * (1.0 - k);
            let card = Rect::from_min_size(pos2(screen.center().x - w / 2.0, top), vec2(w, 10.0));
            let mut cu = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(card.min, vec2(w, screen.height() * 0.8))));
            cu.multiply_opacity(k);
            let dark = cu.visuals().dark_mode;
            egui::Frame::none()
                .fill(cu.visuals().window_fill)
                .rounding(20.0)
                .stroke(Stroke::new(1.0_f32, cu.visuals().widgets.noninteractive.bg_stroke.color))
                .shadow(egui::epaint::Shadow { offset: vec2(0.0, 16.0), blur: 48.0, spread: 0.0, color: Color32::from_black_alpha(if dark { 160 } else { 60 }) })
                .inner_margin(egui::Margin::same(8.0))
                .show(&mut cu, |ui| {
                    ui.set_width(w - 16.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let v = ui.visuals().clone();
                    let weak = v.weak_text_color();
                    // champ de recherche : loupe à gauche, « Échap » à droite
                    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::hover());
                    ui.painter().text(bar.left_center() + vec2(18.0, 0.0), Align2::LEFT_CENTER, icons::SEARCH, FontId::proportional(19.0), weak);
                    let esc = kbd_chip(ui, bar.right_center() - vec2(12.0, 0.0), tr("Échap"));
                    let field = Rect::from_min_max(pos2(bar.min.x + 44.0, bar.min.y), pos2(esc.min.x - 10.0, bar.max.y));
                    let p = self.cmd.as_mut().unwrap();
                    let te = egui::TextEdit::singleline(&mut p.query)
                        .hint_text(tr("Tape une commande, un réglage, un thème, un dossier ou une capture…"))
                        .font(FontId::proportional(17.0))
                        .frame(false)
                        .desired_width(field.width())
                        .vertical_align(egui::Align::Center)
                        .margin(vec2(0.0, 8.0));
                    let r = ui.put(field, te);
                    if p.focus {
                        r.request_focus();
                        p.focus = false;
                    }
                    if r.changed() {
                        p.sel = 0;
                        p.scroll_to = true;
                    }
                    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
                    ui.painter().hline(line.x_range(), line.center().y, Stroke::new(1.0_f32, v.widgets.noninteractive.bg_stroke.color));
                    let q = p.query.clone();
                    let sel = p.sel;
                    let scroll_to = std::mem::take(&mut p.scroll_to);
                    let list = self.commands(&q);
                    let sel = sel.min(list.len().saturating_sub(1));
                    if list.is_empty() {
                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 96.0), Sense::hover());
                        ui.painter().text(r.center() - vec2(0.0, 14.0), Align2::CENTER_CENTER, icons::SEARCH_X, FontId::proportional(24.0), weak);
                        ui.painter().text(r.center() + vec2(0.0, 16.0), Align2::CENTER_CENTER, tr("Aucune commande ne correspond."), FontId::proportional(14.0), weak);
                    }
                    let acc = self.shown_acc;
                    let mut last_group = usize::MAX;
                    egui::ScrollArea::vertical().max_height((screen.height() * 0.55).min(440.0)).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        for (n, Entry { icon, label, hint, cmd: c, group: g, .. }) in list.into_iter().enumerate() {
                            // titre du groupe
                            if g != last_group {
                                last_group = g;
                                let (h, _) = ui.allocate_exact_size(vec2(ui.available_width(), if n == 0 { 26.0 } else { 34.0 }), Sense::hover());
                                ui.painter().text(pos2(h.min.x + 12.0, h.max.y - 8.0), Align2::LEFT_CENTER, group_title(g), FontId::new(12.0, egui::FontFamily::Name("bold".into())), weak);
                            }
                            let (row, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
                            let on = n == sel;
                            if on && scroll_to {
                                ui.scroll_to_rect(row, None);
                            }
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            let pnt = ui.painter();
                            if on {
                                pnt.rect_filled(row, 12.0, acc.gamma_multiply(if dark { 0.2 } else { 0.14 }));
                            } else if resp.hovered() {
                                pnt.rect_filled(row, 12.0, v.widgets.hovered.weak_bg_fill.gamma_multiply(0.6));
                            }
                            // tuile : couleur du thème pour un thème, sinon l'icône de la commande, teintée
                            let tile = Rect::from_center_size(row.left_center() + vec2(24.0, 0.0), vec2(28.0, 28.0));
                            if let Cmd::Theme(key) = &c {
                                let tp = palette(key);
                                pnt.rect_filled(tile, 8.0, tp.win);
                                pnt.rect_filled(Rect::from_min_max(tile.min + vec2(5.0, 5.0), tile.max - vec2(5.0, 5.0)), 4.0, tp.bg);
                                // pastille : la couleur d'accent qu'aura le thème
                                let ta = if self.cfg.accent_auto { let a = theme_accent(key); col(a[0], a[1], a[2]) } else { acc };
                                pnt.circle_filled(tile.center(), 4.0, ta);
                                pnt.rect_stroke(tile, 8.0, Stroke::new(1.0_f32, v.widgets.noninteractive.bg_stroke.color));
                            } else {
                                let tc = tint(&c);
                                let soft = Color32::from_rgba_unmultiplied(tc.r(), tc.g(), tc.b(), if dark { 42 } else { 52 });
                                let fg = if dark { tc.lerp_to_gamma(Color32::WHITE, 0.3) } else { tc.lerp_to_gamma(Color32::BLACK, 0.3) };
                                pnt.rect_filled(tile, 8.0, if on { acc } else { soft });
                                pnt.text(tile.center(), Align2::CENTER_CENTER, icon, FontId::proportional(15.0), if on { on_accent(acc) } else { fg });
                            }
                            // à droite : « Entrée » sur la ligne choisie, sinon le raccourci éventuel
                            let right = if on {
                                kbd_chip(ui, row.right_center() - vec2(10.0, 0.0), &format!("{}  {}", icons::CORNER, tr("Entrée"))).min.x
                            } else if !hint.is_empty() {
                                kbd_chip(ui, row.right_center() - vec2(10.0, 0.0), &hint).min.x
                            } else {
                                row.max.x
                            };
                            let font = if on { FontId::new(15.0, egui::FontFamily::Name("bold".into())) } else { FontId::proportional(15.0) };
                            let mut job = egui::text::LayoutJob::simple_singleline(label, font, v.text_color());
                            job.wrap = egui::text::TextWrapping { max_width: (right - tile.max.x - 24.0).max(40.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
                            let gal = ui.painter().layout_job(job);
                            ui.painter().galley(pos2(tile.max.x + 12.0, row.center().y - gal.size().y / 2.0), gal, v.text_color());
                            if resp.hovered() && ui.input(|i| i.pointer.is_moving()) {
                                if let Some(p) = self.cmd.as_mut() {
                                    p.sel = n;
                                }
                            }
                            if resp.clicked() {
                                chosen = Some(c);
                            }
                        }
                        ui.add_space(4.0);
                    });
                    // pied : les touches utiles
                    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
                    ui.painter().hline(line.x_range(), line.center().y, Stroke::new(1.0_f32, v.widgets.noninteractive.bg_stroke.color));
                    let (foot, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
                    let mut x = foot.min.x + 10.0;
                    for (key, what) in [(icons::ARROW_UP_DOWN, tr("choisir")), (icons::CORNER, tr("valider")), (tr("Échap"), tr("fermer"))] {
                        let r = chip_from_left(ui, pos2(x, foot.center().y), key);
                        let t = ui.painter().text(pos2(r.max.x + 7.0, foot.center().y), Align2::LEFT_CENTER, what, FontId::proportional(12.5), weak);
                        x = t.max.x + 18.0;
                    }
                });
        });
        if close {
            self.cmd = None;
        }
        if let Some(c) = chosen {
            self.cmd = None;
            self.run_cmd(ctx, c);
        }
    }

    /// Lance la commande choisie au clavier (appelé après `palette_keys`).
    pub(super) fn run_pending_cmd(&mut self, ctx: &egui::Context, c: Option<Cmd>) {
        if let Some(c) = c {
            self.run_cmd(ctx, c);
        }
    }
}

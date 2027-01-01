use crate::common::*;
use crate::i18n::*;
use crate::editor;
use crate::kinds::kind_of;
use crate::picker::on_accent;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, FontId, Key, Pos2, Rect, Rounding, Sense, Stroke, TextStyle, TextureHandle,
};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant, SystemTime},
};

pub(crate) mod form;
mod welcome;
pub(crate) mod keywin;
mod grid;
mod importer;
mod dropfiles;
mod pace;
mod palette;
pub(crate) mod hotkeys;
mod settings;
pub(crate) mod ui_kit;
mod uninstall_win;
mod views;
mod home;
mod quick;
mod video_set;
pub(crate) mod vplayer;

use form::*;
use hotkeys::*;
use ui_kit::*;
use crate::icons;


#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Gallery,
    Settings,
    Stats,
}
#[derive(Clone, Copy, PartialEq)]
enum SetCat {
    Shortcuts,
    Capture,
    Files,
    Look,
    Privacy,
    System,
    Video, // après les autres : la couleur de chaque rubrique suit son numéro (cat_tint)
    /// « Réglages rapides » : la page qui s'ouvre d'abord
    Quick,
}

/// Ce qu'il faut refaire pour annuler une action (bouton « Annuler » d'une notification).
enum Undo {
    /// captures mises à la corbeille, et si elles étaient en favori
    Trash(Vec<(PathBuf, bool)>),
    /// capture renommée : son nom actuel et l'ancien
    Rename { now: PathBuf, before: PathBuf },
    /// vidéos passées en clips (vrai), ou clips en vidéos
    Kind(Vec<PathBuf>, bool),
    /// réglages d'avant une réinitialisation
    Cfg(Box<Config>),
}

#[derive(Clone, Copy, PartialEq)]
enum Sort {
    Newest,
    Oldest,
    Name,
    Size,
}
enum Act {
    Open(usize),
    Pick(PathBuf),
    Fav(PathBuf),
    Copy(PathBuf),
    Reveal(PathBuf),
    AskTrash(Vec<PathBuf>), // corbeille : on demande d'abord confirmation
    Path(PathBuf),
    Edit(PathBuf),
    Pin(PathBuf),
    Annotate(PathBuf),
    CopyFile(PathBuf),
    Compare,
    CopyFiles,
    Export,
    Rename(PathBuf),
    Kind(Vec<PathBuf>, bool), // vidéos → clips (vrai), ou clips → vidéos
}

/// Comparateur à curseur (deux images superposées).
struct Cmp {
    a: TextureHandle,
    b: TextureHandle,
    na: String,
    nb: String,
    split: f32,
}

struct App {
    cfg: Config,
    saved: String,
    applied: (String, [u8; 3]),
    shown_pal: Pal,      // palette affichée (mélange pendant un changement de thème)
    shown_acc: Color32,  // couleur d'accent affichée
    theme_anim: Option<(Pal, Color32, Instant)>, // départ d'un changement d'accent : couleurs d'origine + moment
    hwnd: isize,         // fenêtre Windows de la galerie (pour la barre de titre)
    look_key: Option<(bool, [u8; 3])>, // (thème sombre, fond) déjà appliqués à la barre de titre
    cmd: Option<palette::CmdPalette>, // palette de commandes ouverte (Ctrl+K)
    recent: Vec<String>, // dernières commandes lancées depuis la palette (les plus récentes d'abord)
    /// pages visitées (pour les boutons pouce de la souris : précédente, suivante) et la page actuelle
    places: Vec<Place>,
    place_at: usize,
    eco: Option<bool>,   // mode efficacité de Windows appliqué (galerie en arrière-plan)
    vis_cache: Option<(u64, std::rc::Rc<VisGroups>)>, // captures affichées et leurs groupes par jour, recalculés seulement si besoin
    moved: HashMap<PathBuf, PathBuf>, // fichiers rangés par type depuis l'ouverture : avant, après
    thumb_rects: HashMap<usize, Rect>, // position des miniatures affichées (pour l'image qui vole)
    fly_from: Option<Rect>, // miniature d'où part la capture qu'on ouvre
    bring_back: Option<usize>, // capture quittée dans la visionneuse : la grille la ramène à l'écran
    fly: Option<Fly>,    // image qui vole entre sa miniature et la visionneuse
    quiet_close: bool,   // visionneuse quittée pour une autre page (Galerie, autre onglet) : pas de retour en vol
    view_rect: Option<Rect>, // dernière position de l'image dans la visionneuse
    reveal_req: Option<(Pos2, Instant)>, // changement de thème : capture de l'ancien thème demandée (origine du cercle, moment)
    reveal: Option<(TextureHandle, Pos2, Instant)>, // ancien thème en image, qu'un cercle grandissant découvre
    applied_lang: String,
    fonts_cjk: bool, // police chinoise actuellement chargée
    lang_hot: bool,  // réglages rapides : liste des langues survolée ou ouverte (police chinoise)
    tab: Tab,
    items: Vec<Item>,
    favs: HashSet<PathBuf>,
    sel: HashSet<PathBuf>,
    folder: String,
    search: String,
    sort: Sort,
    favs_only: bool,
    kind: u8, // onglet de la galerie : 0 tout, 1 photos, 2 GIF, 3 vidéos, 4 clips (retenu)
    home: bool,     // page « Galerie » (constellation ou logo) plutôt qu'un onglet (retenu)
    gal_open: bool, // onglets de la galerie dépliés dans le menu latéral (retenu)
    thumb_w: f32,
    thumbs: HashMap<PathBuf, Option<Thumb>>,
    thumb_born: HashMap<PathBuf, Instant>, // moment du chargement de chaque miniature (pour son fondu)
    view: Option<usize>,
    full: Option<(PathBuf, TextureHandle)>,
    /// GIF affiché dans la visionneuse : son animation
    gif_play: Option<(PathBuf, crate::gifplay::GifPlayer)>,
    /// vidéo de la visionneuse : son lecteur, s'il a pu l'ouvrir
    vplay: Option<(PathBuf, crate::vdec::Player)>,
    vplay_failed: bool,
    /// position de lecture qu'on glisse : la vidéo jouait-elle avant ?
    vscrub: Option<bool>,
    /// volume de chaque piste audio dans le lecteur (0 à 1), pour toute la séance
    vtrack_vol: [f32; 8],
    /// vitesse de lecture dans la visionneuse (vidéos et GIF), pour toute la séance
    vrate: f32,
    /// le rythme de la fenêtre, pour le journal quand elle saccade
    pace: pace::Pace,
    /// durée des vidéos de la grille (notée avec leur vignette)
    durs: HashMap<PathBuf, Option<f64>>,
    /// date et taille de chaque fichier quand sa vignette et sa durée ont été lues : un autre fichier
    /// arrivé sous le même nom (un enregistrement qui reprend le nom d'un autre, renommé entre-temps)
    /// les fait relire
    stamps: HashMap<PathBuf, (std::time::SystemTime, u64)>,
    zoom: crate::zoom::Zoom,
    autostart: bool,
    admin_start: bool, // tâche « lancer en administrateur » présente
    admin_other: Option<String>, // la tâche lance un autre exe que celui-ci (son chemin)
    /// avertissement « la tâche en administrateur lance un autre Shirokap » (une fois par emplacement de l'exe)
    admin_notice: Option<String>,
    notice_job: Option<std::sync::mpsc::Receiver<Result<(), String>>>,
    notice_err: bool,
    elevated: bool,    // cette fenêtre (et donc Shirokap) tourne en administrateur
    /// activation / désactivation en cours du démarrage en administrateur (confirmation de Windows)
    admin_job: Option<(bool, std::sync::mpsc::Receiver<Result<(), String>>)>,
    /// moteur vidéo : installation et test (aperçu technique de la 1.5)
    video: video_set::VideoProto,
    cfg_mtime: Option<std::time::SystemTime>, // date de config.toml lue en dernier (réglages changés depuis le tray)
    fronted: u8, // premières images : on demande le premier plan
    focused: bool,
    status: String,
    stat: (usize, u64),
    rename: Option<(PathBuf, String)>,
    rename_focus: bool, // le champ « Nouveau nom » vient de s'ouvrir : lui donner la main, texte sélectionné
    slideshow: bool,
    slide_at: Instant,
    slide_new_first: bool,
    fullscreen: bool,
    editor: Option<editor::Bench>, // éditeur d'annotations, ou coupe d'un GIF
    compare: Option<Cmp>,
    recording: Option<usize>, // raccourci en cours d'enregistrement
    toast: Option<(String, Instant, Option<Undo>)>,
    import: Option<crate::import::Job>, // fichiers en train d'être importés
    import_next: Vec<PathBuf>, // déposés pendant ce temps : importés ensuite
    undo_next: Option<Undo>, // action annulable liée au prochain message (bouton « Annuler » de la notification)
    rename_dlg: Option<(PathBuf, String)>,
    old_log: Option<u64>, // vieux journal d'OBS trop gros (sa taille) : proposer de le supprimer
    old_log_kept: bool,
    confirm_trash: Option<Vec<PathBuf>>, // captures sélectionnées à mettre à la corbeille, en attente de confirmation
    sidebar_open: bool,
    set_cat: SetCat,
    show_welcome: bool,
    confirm_log: bool, // « Vider le journal » (Paramètres > Système), en attente de confirmation
    confirm_uninstall: bool, // « Désinstaller… » (même page), en attente de confirmation
    show_licenses: bool, // fenêtre « Licences » (Paramètres > Système > À propos)
    license_tab: usize,  // licence affichée : 0 Shirokap, 1 Inter, 2 Lucide, 3 conditions de NOTICE.md, 4 OBS
    shown_tab: Tab,      // onglet affiché à l'image précédente
    tab_at: Instant,     // moment du dernier changement d'onglet (pour le fondu)
    grid_sig: u64,       // filtres de la grille (dossier, recherche, tri…) à l'image précédente
    grid_at: Instant,    // départ de l'apparition en cascade des miniatures
    shown_view: Option<usize>, // capture affichée à l'image précédente
    view_at: Instant,    // ouverture / changement de capture dans la visionneuse
    view_dir: f32,       // -1 : précédente, 1 : suivante, 0 : ouverture depuis la grille
    shown_cat: SetCat,   // rubrique des paramètres affichée à l'image précédente
    cat_at: Instant,     // changement de rubrique des paramètres
    sel_size: u64,       // poids total de la sélection (gardé lui aussi)
    sel_shown: usize,    // nombre affiché dans la barre de sélection (gardé pendant qu'elle se replie)
    sheet_rect: Rect,    // feuille de contenu (pour placer les éléments flottants)
    narrow: bool,                // fenêtre étroite : le menu latéral se replie tout seul
    nav_restore: Option<bool>,   // état du menu à rétablir quand la fenêtre redevient large
}

/// Fenêtre « Raccourci » ouverte depuis le menu du tray (voir keywin.rs).
pub fn run_hotkey(idx: usize) {
    keywin::run(idx);
}

/// Fenêtre de désinstallation : renvoie le code de sortie lu par le désinstallateur. `portable` : elle fait
/// tout elle-même.
pub fn run_uninstall(portable: bool) -> i32 {
    uninstall_win::run(portable)
}

/// `edit` : capture à ouvrir directement dans l'éditeur (depuis l'aperçu flottant). `centered` : au milieu de
/// l'écran principal, au lieu de la place que Windows choisit.
pub fn run(settings: bool, edit: Option<String>, page: &str, centered: bool) {
    let page = page.to_string();
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1100.0, 700.0])
        .with_min_inner_size([720.0, 480.0]);
    if let Ok(i) = image::load_from_memory(include_bytes!("../../assets/logo.png")) {
        let i = i.resize_exact(64, 64, image::imageops::FilterType::Lanczos3).to_rgba8();
        viewport = viewport.with_icon(egui::IconData { rgba: i.into_raw(), width: 64, height: 64 });
    }
    let opts = eframe::NativeOptions { viewport, centered, ..Default::default() };
    let _ = eframe::run_native(
        "Shirokap",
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
            let mut app = App::new(&cc.egui_ctx, settings, hwnd);
            dropfiles::accept(hwnd, &cc.egui_ctx);
            match page.as_str() {
                "system" => app.set_cat = SetCat::System,
                "video" => app.set_cat = SetCat::Video,
                _ => {}
            }
            app.check_admin_notice();
            if let Some(p) = edit {
                app.open_path(&cc.egui_ctx, std::path::Path::new(&p));
            }
            Ok(Box::new(app))
        }),
    );
}

// ---------- application ----------
impl App {
    fn new(ctx: &egui::Context, settings: bool, hwnd: isize) -> Self {
        let cfg = Config::load();
        let ui_state = load_ui();
        let old_log = if ui_state.old_log_kept { None } else { video_set::old_obs_log(&cfg) };
        let _ = std::fs::remove_file(gallery_cmd_path()); // pas de vieille demande oubliée
        let dir = cfg.save_dir.clone();
        std::thread::spawn(move || clean_work_files(&dir));
        install_fonts(ctx);
        apply_style(ctx, &cfg);
        // rangement par type : ce qui est encore dans le dossier principal rejoint le dossier de son type,
        // avant que la galerie ne lise la liste
        let mut favs = load_favs();
        let moved = if cfg.folder_per_kind && crate::kinds::ours(Path::new(&cfg.save_dir)) { crate::kinds::sort(Path::new(&cfg.save_dir)) } else { Vec::new() };
        follow_favs(&mut favs, &moved);
        Self {
            items: list_items(&cfg.save_dir),
            saved: toml::to_string(&cfg).unwrap_or_default(),
            applied: (cfg.theme.clone(), cfg.accent_rgb()),
            shown_pal: palette(&cfg.theme),
            shown_acc: accent(&cfg),
            theme_anim: None,
            reveal_req: None,
            cmd: None,
            recent: palette::load_recent(),
            places: Vec::new(),
            place_at: 0,
            eco: None,
            vis_cache: None,
            thumb_rects: HashMap::new(),
            fly_from: None,
            bring_back: None,
            import: None,
            import_next: Vec::new(),
            fly: None,
            quiet_close: false,
            view_rect: None,
            hwnd,
            look_key: None,
            reveal: None,
            applied_lang: cfg.language.clone(),
            fonts_cjk: lang() == ZH,
            lang_hot: false,
            cfg,
            tab: if settings { Tab::Settings } else { Tab::Gallery },
            favs,
            sel: HashSet::new(),
            folder: String::new(),
            search: String::new(),
            sort: match ui_state.sort {
                1 => Sort::Oldest,
                2 => Sort::Name,
                3 => Sort::Size,
                _ => Sort::Newest,
            },
            favs_only: ui_state.favs_only,
            kind: ui_state.kind.min(4),
            home: ui_state.home,
            gal_open: ui_state.gallery_open,
            thumb_w: ui_state.thumb_w.clamp(120.0, 420.0),
            thumbs: HashMap::new(),
            thumb_born: HashMap::new(),
            view: None,
            full: None,
            gif_play: None,
            vplay: None,
            vplay_failed: false,
            vscrub: None,
            vtrack_vol: [1.0; 8],
            vrate: 1.0,
            pace: pace::Pace::new(),
            durs: HashMap::new(),
            stamps: HashMap::new(),
            zoom: Default::default(),
            autostart: autostart_enabled(),
            admin_start: admin_task_exists(),
            admin_other: admin_task_other(),
            admin_notice: None,
            notice_job: None,
            notice_err: false,
            elevated: is_elevated(),
            admin_job: None,
            video: Default::default(),
            cfg_mtime: config_mtime(),
            fronted: 0,
            focused: true,
            status: if moved.is_empty() { String::new() } else { ic(icons::FOLDER_TREE, &trf("{0} fichier(s) rangé(s) dans le dossier de leur type", &[&moved.len()])) },
            moved: moved.into_iter().collect(),
            stat: (0, 0),
            rename: None,
            rename_focus: false,
            slideshow: false,
            slide_at: Instant::now(),
            slide_new_first: ui_state.slide_new_first,
            fullscreen: false,
            editor: None,
            compare: None,
            recording: None,
            toast: None,
            undo_next: None,
            rename_dlg: None,
            old_log,
            old_log_kept: ui_state.old_log_kept,
            confirm_trash: None,
            sidebar_open: ui_state.sidebar,
            set_cat: SetCat::Quick,
            show_welcome: !ui_state.welcomed,
            confirm_log: false,
            confirm_uninstall: false,
            show_licenses: false,
            license_tab: 0,
            shown_tab: Tab::Gallery,
            tab_at: Instant::now() - Duration::from_secs(1),
            grid_sig: 0,
            grid_at: Instant::now(),
            shown_view: None,
            view_at: Instant::now(),
            view_dir: 0.0,
            shown_cat: SetCat::Quick,
            cat_at: Instant::now() - Duration::from_secs(1),
            sel_size: 0,
            sel_shown: 0,
            sheet_rect: Rect::NOTHING,
            narrow: false,
            nav_restore: None,
        }
    }

    /// Captures affichées et leurs groupes par jour, gardées en cache tant que rien ne change
    /// (captures, favoris, recherche, dossier, tri, jour, langue) : inutile de tout refaire à chaque image.
    fn vis_groups(&mut self) -> std::rc::Rc<VisGroups> {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.items.len().hash(&mut h);
        for it in &self.items {
            it.size.hash(&mut h);
            it.modified.hash(&mut h);
        }
        self.items.first().map(|i| &i.path).hash(&mut h);
        self.favs.len().hash(&mut h);
        if self.favs_only {
            let mut f: Vec<&PathBuf> = self.favs.iter().collect();
            f.sort();
            f.hash(&mut h);
        }
        (&self.search, &self.folder, self.sort as u8, self.favs_only, self.kind, crate::i18n::lang()).hash(&mut h);
        chrono::Local::now().date_naive().hash(&mut h);
        let key = h.finish();
        if let Some((k, c)) = &self.vis_cache {
            if *k == key {
                return c.clone();
            }
        }
        let vis = self.visible();
        // nombre de captures de chaque type (onglets du menu latéral), « Tout » compris
        let mut totals = [0usize; 5];
        for it in &self.items {
            totals[kind_of(&it.path) as usize] += 1;
        }
        totals[0] = self.items.len();
        let by_date = matches!(self.sort, Sort::Newest | Sort::Oldest);
        let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
        for &i in &vis {
            let label = if by_date { day_label(self.items[i].modified) } else { String::new() };
            if groups.last().map(|g| g.0 == label).unwrap_or(false) {
                groups.last_mut().unwrap().1.push(i);
            } else {
                groups.push((label, vec![i]));
            }
        }
        let c = std::rc::Rc::new(VisGroups { vis, groups, totals });
        self.vis_cache = Some((key, c.clone()));
        c
    }

    /// La capture passe-t-elle les filtres dossier, favoris et recherche (`q` en minuscules) ?
    fn passes(&self, i: usize, q: &str) -> bool {
        let it = &self.items[i];
        (self.folder.is_empty() || it.folder == self.folder)
            && (!self.favs_only || self.favs.contains(&it.path))
            && (q.is_empty() || file_name(&it.path).to_lowercase().contains(q))
    }

    fn visible(&self) -> Vec<usize> {
        let q = self.search.to_lowercase();
        let mut v: Vec<usize> = (0..self.items.len())
            .filter(|&i| self.passes(i, &q) && (self.kind == 0 || kind_of(&self.items[i].path) == self.kind))
            .collect();
        match self.sort {
            Sort::Newest => {}
            Sort::Oldest => v.reverse(),
            Sort::Name => v.sort_by_key(|&i| file_name(&self.items[i].path).to_lowercase()),
            Sort::Size => v.sort_by_key(|&i| std::cmp::Reverse(self.items[i].size)),
        }
        v
    }

    fn toggle_fav(&mut self, p: PathBuf) {
        if !self.favs.remove(&p) {
            self.favs.insert(p);
        }
        save_favs(&self.favs);
    }

    fn trash(&mut self, paths: Vec<PathBuf>) {
        let mut done: Vec<(PathBuf, bool)> = Vec::new();
        for p in &paths {
            let fav = self.favs.contains(p);
            if trash::delete(p).is_ok() {
                done.push((p.clone(), fav));
                let _ = std::fs::remove_file(thumb_path(p));
                self.thumbs.remove(p);
                self.favs.remove(p);
                self.sel.remove(p);
            }
        }
        let before = self.items.len();
        self.items.retain(|it| it.path.exists());
        let gone = before - self.items.len();
        if gone > 0 {
            self.status = ic(icons::TRASH, &trf("{0} élément(s) mis à la corbeille", &[&gone]));
            self.undo_next = Some(Undo::Trash(done));
        }
        self.full = None;
        save_favs(&self.favs);
    }

    /// Met la fenêtre au premier plan, à la taille qu'elle a (réduite : elle revient comme elle était).
    fn bring_to_front(&self, ctx: &egui::Context) {
        unminimize(self.hwnd);
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    /// Ouvre une capture demandée de l'extérieur (aperçu flottant) : l'éditeur pour une image ou un
    /// GIF, la visionneuse pour une vidéo (dans son onglet, sans autre filtre).
    fn open_path(&mut self, ctx: &egui::Context, p: &Path) {
        // demandé juste avant d'être rangé dans le dossier de son type
        let p = &self.moved.get(p).filter(|_| !p.exists()).cloned().unwrap_or_else(|| p.to_path_buf());
        self.tab = Tab::Gallery;
        if !is_video(p) {
            self.editor = editor::Bench::open(ctx, p);
            return;
        }
        self.items = list_items(&self.cfg.save_dir); // le clip vient peut-être d'arriver
        if let Some(i) = self.items.iter().position(|it| it.path == *p) {
            self.kind = kind_of(p);
            self.home = false;
            self.favs_only = false;
            self.folder.clear();
            self.search.clear();
            self.sel.clear();
            self.editor = None;
            self.view = Some(i);
            self.view_dir = 0.0;
        }
    }

    /// Ouvre la page « Galerie » (logo, au choix dans Paramètres > Apparence).
    fn open_home(&mut self) {
        self.tab = Tab::Gallery;
        if !self.home {
            self.home = true;
            self.quiet_close = self.view.is_some(); // on change de page : l'image ne rejoint pas sa miniature
            self.view = None;
            self.sel.clear();
            self.save_state();
        }
    }

    /// Ouvre la galerie sur un type (onglet du menu latéral), retenu pour la prochaine ouverture.
    fn pick_kind(&mut self, k: u8) {
        self.tab = Tab::Gallery;
        if self.kind != k || self.home {
            self.kind = k;
            self.home = false;
            self.quiet_close = self.view.is_some(); // autre onglet : la miniature n'y est peut-être pas
            self.view = None;
            self.sel.clear();
            self.grid_at = Instant::now(); // la grille apparaît en cascade, comme à l'ouverture
            self.save_state(); // retenu à la prochaine ouverture
        }
    }

    /// Reprend les réglages enregistrés par un autre processus (menu du tray). Seuls les réglages qui ont
    /// changé sur le disque sont repris : une modification pas encore enregistrée ici est gardée.
    fn merge_disk_config(&mut self) {
        let disk = toml::to_string(&Config::load()).unwrap_or_default();
        if disk.is_empty() || disk == self.saved {
            return;
        }
        let cur = toml::to_string(&self.cfg).unwrap_or_default();
        if let (Ok(old), Ok(new), Ok(mut mine)) = (self.saved.parse::<toml::Table>(), disk.parse::<toml::Table>(), cur.parse::<toml::Table>()) {
            for (k, v) in &new {
                if old.get(k) != Some(v) {
                    mine.insert(k.clone(), v.clone());
                }
            }
            if let Ok(c) = toml::from_str::<Config>(&toml::to_string(&mine).unwrap_or_default()) {
                self.cfg = c;
            }
        }
        self.saved = disk;
        self.autostart = autostart_enabled();
        self.admin_start = admin_task_exists();
    }

    /// Annule une action (bouton « Annuler » de sa notification).
    fn undo(&mut self, u: Undo) {
        match u {
            Undo::Trash(list) => {
                // on retrouve les fichiers dans la corbeille de Windows (le plus récent s'il y en a plusieurs)
                // (chemins comparés sans tenir compte de la casse ni du préfixe \\?\ : Windows ne les distingue pas)
                let key = |p: &Path| {
                    let s = p.to_string_lossy().replace('/', "\\").to_lowercase();
                    s.strip_prefix("\\\\?\\").map(str::to_string).unwrap_or(s)
                };
                let want: HashSet<String> = list.iter().map(|(p, _)| key(p)).collect();
                let mut found: HashMap<String, trash::TrashItem> = HashMap::new();
                if let Ok(items) = trash::os_limited::list() {
                    for it in items {
                        let k = key(&it.original_path());
                        if want.contains(&k) && found.get(&k).map(|o| o.time_deleted < it.time_deleted).unwrap_or(true) {
                            found.insert(k, it);
                        }
                    }
                }
                let n = found.len();
                if n > 0 && trash::os_limited::restore_all(found.into_values()).is_ok() {
                    for (p, fav) in list {
                        if fav && p.exists() {
                            self.favs.insert(p);
                        }
                    }
                    save_favs(&self.favs);
                    self.items = list_items(&self.cfg.save_dir);
                    self.status = ic(icons::UNDO, &trf("{0} élément(s) restauré(s)", &[&n]));
                } else {
                    self.status = ic(icons::ALERT, tr("Impossible de restaurer depuis la corbeille"));
                }
            }
            Undo::Rename { now, before } => {
                let stem = before.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                self.rename_file(&now, &stem);
                self.undo_next = None; // pas d'« Annuler » sur l'annulation
                if before.exists() {
                    self.status = ic(icons::UNDO, tr("Action annulée"));
                }
            }
            Undo::Kind(list, clip) => {
                let done = self.convert(list, !clip);
                self.undo_next = None;
                if done {
                    self.status = ic(icons::UNDO, tr("Action annulée"));
                }
            }
            Undo::Cfg(prev) => {
                self.cfg = *prev;
                self.status = ic(icons::UNDO, tr("Action annulée"));
            }
        }
    }

    fn hotkey_field(&mut self, idx: usize) -> &mut String {
        hotkey_mut(&mut self.cfg, idx)
    }

    /// Pilule « Modifications non enregistrées · Annuler · Enregistrer », collée en bas de la feuille de
    /// contenu tant qu'il reste quelque chose à enregistrer (ou qu'un raccourci est invalide).
    fn save_pill(&mut self, ctx: &egui::Context) {
        let ok = hotkeys_ok(&self.cfg);
        let dirty = toml::to_string(&self.cfg).unwrap_or_default() != self.saved;
        let k = ctx.animate_bool_with_time_and_easing(egui::Id::new("save_pill"), dirty || !ok, crate::motion::t(anim::ENTER), egui::emath::easing::cubic_out);
        if k < 0.01 || self.sheet_rect == Rect::NOTHING {
            return;
        }
        let acc = self.shown_acc;
        let sheet = self.sheet_rect;
        let pos = pos2(sheet.center().x, sheet.max.y - 18.0 + 28.0 * (1.0 - k));
        egui::Area::new(egui::Id::new("save_pill_area"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .pivot(Align2::CENTER_BOTTOM)
            .show(ctx, |ui| {
                ui.multiply_opacity(k);
                let dark = ui.visuals().dark_mode;
                let fill = ui.visuals().widgets.inactive.weak_bg_fill;
                egui::Frame::none()
                    .fill(fill)
                    .rounding(24.0)
                    .shadow(egui::epaint::Shadow { offset: vec2(0.0, 12.0), blur: 32.0, spread: 0.0, color: Color32::from_black_alpha(if dark { 150 } else { 50 }) })
                    .inner_margin(egui::Margin { left: 18.0, right: 6.0, top: 6.0, bottom: 6.0 })
                    .show(ui, |ui| {
                        even_row(ui, |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let (dot, msg) = if ok {
                                (col(251, 191, 36), tr("Modifications non enregistrées"))
                            } else {
                                (col(248, 113, 113), tr("Un raccourci est invalide"))
                            };
                            let (r, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                            ui.painter().circle_filled(r.center(), 3.5, dot);
                            ui.add_space(2.0);
                            ui.label(msg);
                            ui.add_space(8.0);
                            let cancel = egui::Button::new(ic(icons::UNDO, tr("Annuler")))
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE)
                                .rounding(18.0)
                                .min_size(vec2(0.0, 36.0));
                            if ui.add_enabled(dirty, cancel).clicked() {
                                self.cfg = Config::load();
                            }
                            let label = egui::RichText::new(ic(icons::SAVE, tr("Enregistrer")))
                                .color(on_accent(acc))
                                .family(egui::FontFamily::Name("bold".into()));
                            let save = egui::Button::new(label).fill(acc).stroke(Stroke::NONE).rounding(18.0).min_size(vec2(0.0, 36.0));
                            if ui.add_enabled(dirty && ok, save).clicked() {
                                self.cfg.save(); // le démon relit la config tout seul
                                self.saved = toml::to_string(&self.cfg).unwrap_or_default();
                                if !self.cfg.palette_recent {
                                    palette::forget_recent(&mut self.recent);
                                }
                                self.items = list_items(&self.cfg.save_dir);
                                self.status = ic(icons::SUCCESS, tr("Enregistré ✔").trim_end_matches('✔').trim_end());
                                // rangement par type activé, ou dossier de Shirokap changé : ce qui y est déjà suit
                                if self.cfg.folder_per_kind && crate::kinds::ours(Path::new(&self.cfg.save_dir)) && self.unsorted() > 0 {
                                    self.sort_files();
                                }
                            }
                        });
                    });
            });
    }

    fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        self.fullscreen = !self.fullscreen;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
    }

    fn edit(&self, p: &Path) {
        let ed = if self.cfg.editor.trim().is_empty() { "mspaint" } else { self.cfg.editor.trim() };
        let _ = Command::new(ed).arg(p).spawn();
    }

    /// Combien de fichiers sont encore dans le dossier principal, hors de celui de leur type.
    fn unsorted(&self) -> usize {
        self.items.iter().filter(|i| i.folder.is_empty() && i.path.parent() == Some(Path::new(&self.cfg.save_dir))).count()
    }

    /// Range maintenant, dans le dossier de leur type, les fichiers du dossier principal.
    fn sort_files(&mut self) {
        let moved = crate::kinds::sort(Path::new(&self.cfg.save_dir));
        self.follow(&moved);
        self.status = if moved.is_empty() {
            ic(icons::ALERT, tr("Aucun fichier n'a pu être rangé (voir le journal)"))
        } else {
            ic(icons::FOLDER_TREE, &trf("{0} fichier(s) rangé(s) dans le dossier de leur type", &[&moved.len()]))
        };
        self.moved.extend(moved);
    }

    /// Des fichiers ont changé de place : la liste, les favoris et les miniatures suivent.
    fn follow(&mut self, moved: &[(PathBuf, PathBuf)]) {
        follow_favs(&mut self.favs, moved);
        for (from, _) in moved {
            self.thumbs.remove(from);
            self.durs.remove(from);
            self.stamps.remove(from);
            self.sel.remove(from);
        }
        self.items = list_items(&self.cfg.save_dir);
        self.vis_cache = None; // (même taille, même date : la liste pourrait passer pour inchangée)
        self.thumb_rects.clear();
        self.full = None;
    }

    /// Passe des vidéos en clips (`clip`), ou des clips en vidéos. Les autres fichiers de `list` sont ignorés.
    /// Faux si l'un d'eux n'a pas pu l'être.
    fn convert(&mut self, list: Vec<PathBuf>, clip: bool) -> bool {
        let root = PathBuf::from(&self.cfg.save_dir);
        let (mut moved, mut failed) = (Vec::new(), 0);
        for p in list.into_iter().filter(|p| is_video(p) && is_clip(p) != clip) {
            match crate::kinds::convert(&root, self.cfg.folder_per_kind, &p, clip) {
                Ok(to) => moved.push((p, to)),
                Err(e) => {
                    log(&format!("change of type: {} : {e}", p.display()));
                    failed += 1;
                }
            }
        }
        self.follow(&moved);
        if failed > 0 {
            self.status = ic(icons::ALERT, &trf("{0} en échec (voir le journal)", &[&failed]));
        } else if !moved.is_empty() {
            self.status = if clip { ic(icons::CLIP, &trf("{0} vidéo(s) passée(s) en clip", &[&moved.len()])) } else { ic(icons::VIDEO, &trf("{0} clip(s) passé(s) en vidéo", &[&moved.len()])) };
        }
        if !moved.is_empty() {
            self.undo_next = Some(Undo::Kind(moved.into_iter().map(|(_, to)| to).collect(), clip));
        }
        failed == 0
    }

    fn rename_file(&mut self, old: &Path, new_stem: &str) {
        let stem = clean(new_stem, 120);
        if stem.is_empty() {
            return;
        }
        let ext = old.extension().and_then(|e| e.to_str()).unwrap_or("png");
        // un clip reste un clip quel que soit son nom : la marque est dans le fichier (un clip d'avant la
        // 1.5.2, reconnu à son « .clip », la reçoit ici). Si elle ne peut pas être écrite (fichier en
        // lecture seule…), le « .clip » est gardé dans le nom.
        let keep = is_clip(old) && !stem.to_ascii_lowercase().ends_with(".clip") && mark_clip(old).is_err();
        let newp = old.with_file_name(format!("{stem}{}.{ext}", if keep { ".clip" } else { "" }));
        if newp.exists() {
            self.status = ic(icons::ALERT, tr("Ce nom existe déjà"));
            return;
        }
        if std::fs::rename(old, &newp).is_ok() {
            let _ = std::fs::remove_file(thumb_path(old));
            self.thumbs.remove(old);
            if self.favs.remove(old) {
                self.favs.insert(newp.clone());
                save_favs(&self.favs);
            }
            self.sel.remove(old);
            self.items = list_items(&self.cfg.save_dir);
            if self.view.is_some() {
                self.view = self.items.iter().position(|it| it.path == newp);
            }
            self.full = None;
            self.status = ic(icons::RENAME, tr("Fichier renommé"));
            self.undo_next = Some(Undo::Rename { now: newp, before: old.to_path_buf() });
        }
    }

    /// Mémorise l'état de l'interface (taille des miniatures, tri, menu, accueil vu).
    fn save_state(&self) {
        save_ui(&UiState {
            thumb_w: self.thumb_w,
            sort: match self.sort {
                Sort::Newest => 0,
                Sort::Oldest => 1,
                Sort::Name => 2,
                Sort::Size => 3,
            },
            favs_only: self.favs_only,
            kind: self.kind,
            home: self.home,
            gallery_open: self.gal_open,
            sidebar: self.nav_restore.unwrap_or(self.sidebar_open), // pas le repli automatique
            welcomed: !self.show_welcome,
            old_log_kept: self.old_log_kept,
            slide_new_first: self.slide_new_first,
        });
    }
}

impl App {
    /// La tâche « en administrateur » lance un autre exe (celui-ci a été déplacé, ou une autre version
    /// est gardée ailleurs) : on prévient une seule fois par emplacement de cet exe.
    fn check_admin_notice(&mut self) {
        let Some(other) = self.admin_other.clone() else { return };
        if self.admin_notice.is_some() {
            return;
        }
        let me = self_exe().map(|p| p.display().to_string()).unwrap_or_default();
        if std::fs::read_to_string(admin_notice_path()).ok().as_deref() == Some(me.as_str()) {
            return; // déjà prévenu pour cet emplacement
        }
        let _ = std::fs::write(admin_notice_path(), &me);
        self.admin_notice = Some(other);
        self.notice_err = false;
    }

    /// Avertissement en haut à droite, par-dessus n'importe quel onglet : il ne bloque rien. « Mettre à
    /// jour et redémarrer » fait pointer la tâche vers cet exe (confirmation de Windows), puis relance
    /// Shirokap en administrateur ; la croix le ferme (Paramètres > Système le permet toujours).
    fn admin_notice_ui(&mut self, ctx: &egui::Context) {
        let Some(old) = self.admin_notice.clone() else { return };
        if let Some(rx) = &self.notice_job {
            match rx.try_recv() {
                Ok(Ok(())) => {
                    self.notice_job = None;
                    self.admin_notice = None;
                    self.admin_start = admin_task_exists();
                    self.admin_other = if self.admin_start { admin_task_other() } else { None };
                    if self.elevated {
                        self.status = ic(icons::CHECK, tr("Démarrage en tant qu'administrateur mis à jour"));
                    } else {
                        send_to_daemon("restart_admin:gallery");
                        self.status = ic(icons::SHIELD, tr("Shirokap redémarre en tant qu'administrateur…"));
                    }
                    return;
                }
                Ok(Err(e)) => {
                    log(&format!("administrator start: {e}"));
                    self.notice_job = None;
                    self.notice_err = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(200)),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.notice_job = None,
            }
        }
        let busy = self.notice_job.is_some();
        let (mut close, mut update) = (false, false);
        egui::Area::new(egui::Id::new("admin_notice"))
            .anchor(Align2::RIGHT_TOP, vec2(-22.0, 64.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).inner_margin(egui::Margin::same(16.0)).show(ui, |ui| {
                    ui.set_width(380.0);
                    let (text, weak) = (ui.visuals().text_color(), ui.visuals().weak_text_color());
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(icons::SHIELD).size(18.0).color(warn(ui)));
                        ui.label(bold_text(tr("Démarrage en tant qu'administrateur"), 15.0).color(text));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            // croix : rouge plein au survol, croix blanche (lisible sur tous les thèmes)
                            let (r, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
                            let h = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), crate::motion::t(0.12));
                            let red = Color32::from_rgb(220, 38, 38);
                            ui.painter().rect_filled(r, 13.0, red.gamma_multiply(h));
                            ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::CLOSE, FontId::proportional(14.0), text.lerp_to_gamma(Color32::WHITE, h));
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if resp.on_hover_text(tr("Fermer")).clicked() {
                                close = true;
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(tr("Au démarrage de Windows, la tâche planifiée lance un autre Shirokap :")).color(text));
                    ui.label(egui::RichText::new(&old).monospace().size(12.0).color(weak));
                    ui.add_space(2.0);
                    let how = if self.elevated {
                        tr("Mets-la à jour pour qu'elle lance celui-ci (Windows demande une confirmation).")
                    } else {
                        tr("Mets-la à jour pour qu'elle lance celui-ci : Windows demande une confirmation, puis Shirokap redémarre en tant qu'administrateur.")
                    };
                    ui.label(egui::RichText::new(how).color(text));
                    if busy {
                        ui.label(egui::RichText::new(tr("Confirme le changement dans la fenêtre de Windows…")).color(weak));
                    } else if self.notice_err {
                        ui.label(egui::RichText::new(tr("Annulé : Windows n'a pas confirmé le changement")).color(warn(ui)));
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let label = if self.elevated { tr("Mettre à jour") } else { tr("Mettre à jour et redémarrer") };
                        if ui.add_enabled_ui(!busy, |ui| accent_pill(ui, icons::SHIELD, label)).inner.clicked() {
                            update = true;
                        }
                    });
                    ui.add_space(2.0);
                    ui.label(egui::RichText::new(tr("Tu peux aussi le faire dans Paramètres › Système › Démarrage.")).size(12.5).color(weak));
                });
            });
        if close {
            self.admin_notice = None;
        }
        if update && !busy {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(set_admin_start(true));
            });
            self.notice_job = Some(rx);
            self.notice_err = false;
        }
    }
}

impl eframe::App for App {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_state();
        // un import, un export en cours s'arrête proprement, sans laisser de fichier à moitié écrit
        self.import = None;
        if let Some(e) = &self.editor {
            e.stop_work();
        }
    }

    fn update(&mut self, ctx: &egui::Context, f: &mut eframe::Frame) {
        let start = Instant::now();
        self.pace.begin(start, f.info().cpu_usage.unwrap_or(0.0));
        self.whole(ctx);
        self.pace.end(start, ctx.has_requested_repaint());
    }
}

impl App {
    /// Toute la fenêtre, à chaque image.
    fn whole(&mut self, ctx: &egui::Context) {
        crate::common::keep_crash_filter(); // un pilote graphique peut avoir posé le sien
        if self.view.is_none() {
            self.gif_play = None; // visionneuse fermée : l'animation s'arrête
            self.vplay = None; // et la vidéo (son fil de décodage avec)
            self.vrate = 1.0; // la prochaine visionneuse repart à la vitesse normale
        }
        // réglages changés ailleurs (menu du tray) : on les reprend, sans perdre ce qui est en cours ici
        let m = config_mtime();
        if m != self.cfg_mtime {
            self.cfg_mtime = m;
            self.merge_disk_config();
        }
        // demande du tray quand la galerie est déjà ouverte (« Ouvrir la galerie », « Paramètres… ») : le démon dépose un
        // fichier puis met la fenêtre au premier plan, ce qui la redessine
        if let Ok(c) = std::fs::read_to_string(gallery_cmd_path()) {
            let _ = std::fs::remove_file(gallery_cmd_path());
            match c.trim() {
                c @ ("settings" | "settings:system" | "settings:video") => {
                    if self.fullscreen && self.view.is_some() {
                        self.toggle_fullscreen(ctx); // visionneuse en plein écran : on en sort d'abord
                    }
                    // « Paramètres… » : la page des réglages rapides, comme en cliquant sur « Paramètres »
                    self.tab = Tab::Settings;
                    if c == "settings" {
                        self.set_cat = SetCat::Quick;
                    }
                    if c == "settings:video" {
                        self.set_cat = SetCat::Video;
                    }
                    if c == "settings:system" {
                        self.set_cat = SetCat::System;
                        // la tâche « en administrateur » a pu changer d'état (exe déplacé)
                        self.admin_start = admin_task_exists();
                        self.admin_other = if self.admin_start { admin_task_other() } else { None };
                    }
                }
                // « Ouvrir la galerie » : retour à l'onglet Galerie (visionneuse ou éditeur ouverts y restent)
                "show" => {
                    self.tab = Tab::Gallery;
                    // relancé après avoir déplacé l'exe : la tâche en administrateur est peut-être à mettre à jour
                    self.admin_start = admin_task_exists();
                    self.admin_other = if self.admin_start { admin_task_other() } else { None };
                    self.check_admin_notice();
                }
                // « Annoter » depuis l'aperçu flottant : l'éditeur s'ouvre sur cette capture
                s if s.starts_with("edit:") => {
                    if self.fullscreen && self.view.is_some() {
                        self.toggle_fullscreen(ctx);
                    }
                    self.open_path(ctx, std::path::Path::new(&s[5..]));
                }
                _ => {}
            }
            self.bring_to_front(ctx);
        }
        // à l'ouverture : passer devant les autres fenêtres (ouverte depuis le tray, elle restait derrière) ;
        // sur quelques images, car la fenêtre n'est visible (et donc activable) qu'après la première
        if self.fronted < 4 {
            self.fronted += 1;
            self.bring_to_front(ctx);
            ctx.request_repaint();
        }

        // F11 : plein écran depuis n'importe quel écran ; Échap en sort (hors visionneuse, qui gère son propre Échap)
        if ctx.input(|i| i.key_pressed(Key::F11)) {
            self.toggle_fullscreen(ctx);
        }
        if self.fullscreen
            && self.view.is_none()
            && self.editor.is_none()
            && self.compare.is_none()
            && ctx.input(|i| i.key_pressed(Key::Escape))
        {
            self.toggle_fullscreen(ctx);
        }
        // Ctrl+B : ouvrir / réduire le menu latéral
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::B)) && !ctx.wants_keyboard_input() {
            self.sidebar_open = !self.sidebar_open;
        }
        // tâche « en administrateur » à mettre à jour (exe déplacé) : avertissement, sur tous les onglets
        self.admin_notice_ui(ctx);
        self.import_tick(ctx);
        // les messages d'état deviennent de petites notifications éphémères ; une action annulable
        // (corbeille, renommage, réinitialisation) y ajoute un bouton « Annuler »
        if !self.status.is_empty() {
            self.toast = Some((std::mem::take(&mut self.status), Instant::now(), self.undo_next.take()));
        }
        self.undo_next = None;
        // durée d'affichage : un peu plus longue s'il y a de quoi annuler ; le survol la met en pause
        let life = |undo: bool| if undo { 6.5_f32 } else { 4.7 };
        let toast = self.toast.as_ref().map(|(m, t, u)| (m.clone(), t.elapsed().as_secs_f32(), u.is_some()));
        let mut undo_clicked = false;
        match toast {
            Some((_, age, u)) if age > life(u) => self.toast = None,
            Some((msg, age, has_undo)) => {
                // la notification glisse vers le haut en apparaissant, puis s'efface en fondu
                let total = life(has_undo);
                // (animations désactivées : elle est là d'un coup, et disparaît d'un coup)
                let (enter, leave) = if crate::motion::off() {
                    (1.0, if age < total { 1.0 } else { 0.0 })
                } else {
                    (ease_out((age / anim::ENTER).min(1.0)), ((total - age) / 0.45).clamp(0.0, 1.0))
                };
                if age < anim::ENTER || age > total - 0.45 {
                    ctx.request_repaint();
                } else {
                    ctx.request_repaint_after(Duration::from_secs_f32(total - 0.45 - age));
                }
                let shown = egui::Area::new(egui::Id::new("toast"))
                    .anchor(Align2::RIGHT_BOTTOM, vec2(-22.0 + 24.0 * (1.0 - leave), if self.import.is_some() { -112.0 } else { -56.0 } + 40.0 * (1.0 - enter)))
                    .order(egui::Order::Foreground)
                    .interactable(has_undo)
                    .show(ctx, |ui| {
                        ui.multiply_opacity(enter.min(leave));
                        egui::Frame::popup(ui.style()).inner_margin(if has_undo { egui::Margin { left: 16.0, right: 6.0, top: 6.0, bottom: 6.0 } } else { egui::Margin::symmetric(16.0, 10.0) }).show(ui, |ui| {
                          even_row(ui, |ui| {
                            // un message qui commence par une icône : l'icône est mise en couleur (réussite, erreur…)
                            let mut chars = msg.chars();
                            match chars.next() {
                                Some(c) if ('\u{f700}'..='\u{f7ff}').contains(&c) => {
                                    let icon = c.to_string();
                                    // teintes lisibles sur le fond de la notification, thème clair ou sombre
                                    let dark = ui.visuals().dark_mode;
                                    let color = if icon == icons::ALERT || icon == icons::TRASH {
                                        danger(ui)
                                    } else if icon == icons::SUCCESS {
                                        if dark { col(34, 197, 94) } else { col(21, 128, 61) }
                                    } else {
                                        self.shown_acc
                                    };
                                    ui.horizontal(|ui| {
                                        ui.label(egui::RichText::new(icon).size(17.0).color(color));
                                        ui.label(chars.as_str().trim_start());
                                    });
                                }
                                _ => {
                                    ui.label(msg);
                                }
                            }
                            if has_undo {
                                ui.add_space(10.0);
                                if pill(ui, icons::UNDO, undo_label()).on_hover_text(tr("Annule cette action")).clicked() {
                                    undo_clicked = true;
                                }
                            }
                          });
                        });
                    });
                // tant que la souris est sur la notification, elle reste affichée
                if has_undo && shown.response.contains_pointer() && age > anim::ENTER {
                    if let Some(t) = self.toast.as_mut() {
                        t.1 = Instant::now() - Duration::from_secs_f32(anim::ENTER);
                    }
                }
            }
            None => {}
        }
        if undo_clicked {
            if let Some((_, _, Some(u))) = self.toast.take() {
                self.undo(u);
            }
        }
        // fenêtre « Renommer » (depuis le menu clic droit de la galerie)
        let (mut do_rename, mut close) = (None::<(PathBuf, String)>, false);
        if let Some((path, buf)) = &mut self.rename_dlg {
            let opened = std::mem::take(&mut self.rename_focus);
            egui::Window::new(tr("Renommer le fichier"))
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    ui.weak(file_name(path.as_path()));
                    let r = field(ui, buf, "", 360.0);
                    // Entrée valide (le champ garde la main tant que la fenêtre est ouverte : il la
                    // reprenait avant qu'on regarde si Entrée l'avait fait sortir)
                    let enter = ui.input(|i| i.key_pressed(Key::Enter));
                    if opened {
                        focus_all(ui, &r, buf);
                    } else if !enter {
                        r.request_focus();
                    }
                    ui.horizontal(|ui| {
                        if accent_pill(ui, icons::RENAME, tr("Renommer")).clicked() || enter {
                            do_rename = Some((path.clone(), buf.clone()));
                        }
                        if ghost(ui, "", tr("Annuler")).clicked() {
                            close = true;
                        }
                    });
                });
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                close = true;
            }
        }
        if close {
            self.rename_dlg = None;
        }
        if let Some((p, n)) = do_rename {
            self.rename_dlg = None;
            self.rename_file(&p, &n);
        }
        // vieux journal d'OBS, d'une version où il grossissait sans limite : proposé une fois
        if let Some(size) = self.old_log.filter(|_| !self.show_welcome) {
            let text = trf("Un ancien journal d'OBS prend {0} sur ton disque, à cause d'un bug maintenant corrigé. Tu peux le supprimer sans risque.", &[&human(size)]);
            let (answer, later) = dialog(ctx, "old_log", icons::HARD_DRIVE, accent_of(&ctx.style().visuals), tr("Ancien journal vidéo"), true, |ui| {
                ui.label(egui::RichText::new(text).color(ui.visuals().weak_text_color()));
                ui.add_space(14.0);
                let mut answer = None;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if danger_pill(ui, icons::TRASH, tr("Supprimer")).clicked() {
                        answer = Some(true);
                    }
                    if ghost(ui, "", tr("Garder")).clicked() {
                        answer = Some(false);
                    }
                });
                answer
            });
            if answer == Some(true) {
                video_set::drop_obs_logs();
            }
            if answer == Some(false) {
                self.old_log_kept = true; // (Échap ou un clic à côté : on redemandera la prochaine fois)
                self.save_state();
            }
            if answer.is_some() || later {
                self.old_log = None;
            }
        }
        // corbeille (sélection, bouton d'une miniature, clic droit, visionneuse) : on demande confirmation
        // (Entrée confirme, Échap annule)
        if let Some(list) = &self.confirm_trash {
            let what = match list.as_slice() {
                [one] => trf("« {0} » va être mis à la corbeille.", &[&file_name(one)]),
                _ => trf("{0} éléments sélectionnés vont être mis à la corbeille.", &[&list.len()]),
            };
            let lines = [what.as_str(), tr("Tu pourras les récupérer depuis la corbeille de Windows, ou avec « Annuler » dans la notification.")];
            match confirm_dialog(ctx, "trash", icons::TRASH, tr("Mettre à la corbeille ?"), &lines, tr("Mettre à la corbeille"), true) {
                Some(true) => {
                    let v = self.confirm_trash.take().unwrap_or_default();
                    // la capture affichée part : on revient à la galerie (les numéros des captures vont changer)
                    if self.view.and_then(|i| self.items.get(i)).map(|it| v.contains(&it.path)).unwrap_or(false) {
                        self.view = None;
                    }
                    self.trash(v);
                }
                Some(false) => self.confirm_trash = None,
                None => {}
            }
        }
        // « Vider le journal » : on demande confirmation (Entrée confirme, Échap annule)
        if self.confirm_log {
            let lines = [
                tr("Le journal et son ancienne copie seront définitivement effacés."),
                tr("Ils servent à comprendre un problème : garde-les si tu comptes signaler un bug."),
                tr("La sauvegarde du journal, s'il y en a une, est gardée."),
            ];
            match confirm_dialog(ctx, "clear_log", icons::ERASER, tr("Vider le journal ?"), &lines, tr("Vider le journal"), true) {
                Some(true) => {
                    self.confirm_log = false;
                    clear_log();
                    self.status = ic(icons::CHECK, tr("Journal vidé"));
                }
                Some(false) => self.confirm_log = false,
                None => {}
            }
        }
        // « Désinstaller… » : on prévient avant d'ouvrir la fenêtre où l'on choisit
        if self.confirm_uninstall {
            let lines = [tr("Une fenêtre va s'ouvrir : tu y choisiras ce que tu veux supprimer en plus du programme."), tr("Tes captures, GIF, vidéos et clips ne sont pas touchés.")];
            if let Some(yes) = confirm_dialog(ctx, "uninstall", icons::TRASH, tr("Désinstaller Shirokap ?"), &lines, tr("Continuer"), true) {
                self.confirm_uninstall = false;
                if yes {
                    crate::uninstall::open();
                }
            }
        }
        // écran d'accueil (au premier lancement, ou via Paramètres > Système)
        self.welcome_ui(ctx);
        self.licenses_ui(ctx);
        if let Some(idx) = self.recording {
            ctx.request_repaint(); // on lit le clavier en continu pendant l'enregistrement
            match poll_hotkey() {
                Poll::Wait => {}
                Poll::Cancel => self.recording = None,
                Poll::Clear => {
                    self.hotkey_field(idx).clear();
                    self.recording = None;
                }
                Poll::Combo(c) => {
                    *self.hotkey_field(idx) = c;
                    self.recording = None;
                }
            }
        }
        // animations désactivées (aperçu en direct, comme la langue) : aussi celles d'egui
        if self.cfg.no_anim != crate::motion::off() {
            crate::motion::set_off(self.cfg.no_anim);
            apply_style_with(ctx, &self.shown_pal, self.shown_acc);
        }
        if self.cfg.language != self.applied_lang {
            set_lang(&self.cfg.language); // aperçu en direct de la langue
            self.applied_lang = self.cfg.language.clone();
        }
        // police chinoise : pour l'interface en chinois, la page où l'on choisit la langue
        // (le nom « 中文 » doit s'afficher dans toutes les langues) et l'éditeur (texte saisi)
        // (réglages rapides : seulement quand la liste des langues va s'ouvrir, survolée, ou est ouverte ;
        // page de bienvenue : elle a aussi la liste)
        let need_cjk = lang() == ZH
            || (self.tab == Tab::Settings && self.set_cat == SetCat::System)
            || (self.tab == Tab::Settings && self.set_cat == SetCat::Quick && self.lang_hot)
            || self.show_welcome
            || self.editor.is_some();
        if need_cjk != self.fonts_cjk {
            install_fonts_with(ctx, need_cjk);
            self.fonts_cjk = need_cjk;
        }
        // Changement de thème : un cercle part du clic et grandit en révélant le nouveau thème.
        // On photographie d'abord l'écran avec l'ancien thème (la capture arrive à l'image suivante),
        // puis on applique le nouveau dessous et on dessine la photo par-dessus, percée d'un cercle qui grandit.
        // Changement de la seule couleur d'accent : fondu des couleurs.
        let cur = (self.cfg.theme.clone(), self.cfg.accent_rgb());
        if cur != self.applied && self.reveal_req.is_none() {
            if crate::motion::off() {
                // animations désactivées : le nouveau thème, tout de suite
                self.reveal = None;
                self.theme_anim = None;
                self.shown_pal = palette(&self.cfg.theme);
                self.shown_acc = accent(&self.cfg);
                apply_style_with(ctx, &self.shown_pal, self.shown_acc);
                self.applied = cur;
            } else if cur.0 != self.applied.0 {
                let origin = ctx.input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos())).unwrap_or(ctx.screen_rect().center());
                // un cercle était encore en cours (clics rapides) : on le termine d'un coup pour que la photo
                // montre le thème précédent en entier, sans frontière ni liseré figés
                self.reveal = None;
                self.reveal_req = Some((origin, Instant::now()));
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
                ctx.request_repaint();
            } else {
                self.theme_anim = Some((self.shown_pal, self.shown_acc, Instant::now()));
                self.applied = cur;
            }
        }
        if let Some((origin, asked)) = self.reveal_req {
            let shot = ctx.input(|i| {
                i.raw.events.iter().find_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if shot.is_some() || asked.elapsed() > Duration::from_millis(400) {
                if let Some(img) = shot {
                    let tex = ctx.load_texture("theme_reveal", (*img).clone(), egui::TextureOptions::LINEAR);
                    self.reveal = Some((tex, origin, Instant::now()));
                    self.theme_anim = None;
                    self.shown_pal = palette(&self.cfg.theme);
                    self.shown_acc = accent(&self.cfg);
                    apply_style_with(ctx, &self.shown_pal, self.shown_acc);
                } else {
                    // pas de capture possible (pilote graphique) : simple fondu
                    self.theme_anim = Some((self.shown_pal, self.shown_acc, Instant::now()));
                }
                self.applied = (self.cfg.theme.clone(), self.cfg.accent_rgb());
                self.reveal_req = None;
            }
            ctx.request_repaint();
        }
        if let Some((from_pal, from_acc, t0)) = self.theme_anim {
            let t = egui::emath::easing::cubic_in_out(crate::motion::k(t0, anim::THEME));
            self.shown_pal = lerp_pal(&from_pal, &palette(&self.cfg.theme), t);
            self.shown_acc = from_acc.lerp_to_gamma(accent(&self.cfg), t);
            apply_style_with(ctx, &self.shown_pal, self.shown_acc);
            if t >= 1.0 {
                self.theme_anim = None;
            } else {
                ctx.request_repaint();
            }
        }
        // barre de titre de Windows : claire ou sombre, et de la couleur du fond du thème (Windows 11)
        let target_pal = palette(&self.cfg.theme);
        let key = (target_pal.dark, [target_pal.bg.r(), target_pal.bg.g(), target_pal.bg.b()]);
        if self.look_key != Some(key) && self.reveal_req.is_none() {
            self.look_key = Some(key);
            title_bar_look(self.hwnd, target_pal.dark, target_pal.bg);
        }
        let foc = ctx.input(|i| i.focused);
        // galerie au premier plan : pleine vitesse (fluidité) ; en arrière-plan ou réduite : mode efficacité
        // (la feuille verte du gestionnaire des tâches)
        if self.eco != Some(!foc) {
            self.eco = Some(!foc);
            set_background_mode(!foc);
        }
        if foc && !self.focused {
            self.items = list_items(&self.cfg.save_dir); // nouvelles captures au retour sur la fenêtre
        }
        self.focused = foc;

        let immersive = self.fullscreen && self.view.is_some() && self.editor.is_none() && self.compare.is_none();
        let pal = self.shown_pal;
        // fenêtre étroite : le menu latéral se replie pour laisser la place au contenu, puis revient
        // dans son état d'avant quand la fenêtre s'élargit (on peut toujours l'ouvrir à la main entre-temps)
        let narrow = ctx.screen_rect().width() < 940.0;
        if narrow != self.narrow {
            if narrow {
                self.nav_restore = Some(self.sidebar_open);
                self.sidebar_open = false;
            } else if let Some(open) = self.nav_restore.take() {
                self.sidebar_open = open;
            }
            self.narrow = narrow;
        }
        if !immersive {
        // menu latéral : un panneau arrondi posé sur le fond de la fenêtre. Il s'ouvre et se replie
        // en glissant (une colonne d'icônes une fois replié)
        let open_k = ctx.animate_bool_with_time_and_easing(egui::Id::new("nav_open"), self.sidebar_open, crate::motion::t(anim::SIDEBAR), egui::emath::easing::cubic_in_out);
        let nav_w = 76.0 + (236.0 - 76.0) * open_k;
        let wide = nav_w > 196.0;
        egui::SidePanel::left("nav")
            .exact_width(nav_w)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::none().fill(pal.win).inner_margin(egui::Margin { left: 12.0, right: 0.0, top: 12.0, bottom: 12.0 }))
            .show(ctx, |ui| {
                egui::Frame::none().fill(pal.bg).rounding(18.0).inner_margin(egui::Margin::symmetric(10.0, 16.0)).show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.spacing_mut().item_spacing.y = 4.0;
                if wide {
                    ui.multiply_opacity(((nav_w - 196.0) / 40.0).clamp(0.0, 1.0));
                    ui.horizontal(|ui| {
                        ui.add_space(4.0);
                        logo_mark(ui);
                        ui.label(bold_text("Shirokap", 17.0));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if sidebar_icon_button(ui).on_hover_text(tr("Réduire le menu (Ctrl+B)")).clicked() {
                                self.sidebar_open = false;
                            }
                        });
                    });
                    ui.add_space(18.0);
                    // galerie : sa page, puis un onglet par type avec son nombre (pliables)
                    let totals = self.vis_groups().totals;
                    let in_gallery = self.tab == Tab::Gallery;
                    let (head, fold) = nav_head(ui, in_gallery && self.home, in_gallery, self.gal_open, icons::GALLERY, tr("Galerie"));
                    if fold.clicked() {
                        self.gal_open = !self.gal_open;
                        self.save_state();
                    } else if head.clicked() {
                        self.open_home();
                    }
                    let fold_k = ctx.animate_bool_with_time_and_easing(egui::Id::new("gal_fold"), self.gal_open, crate::motion::t(0.22), egui::emath::easing::cubic_in_out);
                    if fold_k > 0.001 {
                        // les onglets glissent sous « Galerie » en se dépliant
                        let full_h = 5.0 * 34.0 + 4.0 * 4.0;
                        let w = ui.available_width();
                        let (slot, _) = ui.allocate_exact_size(vec2(w, full_h * fold_k), Sense::hover());
                        let mut sub = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(slot.min - vec2(0.0, full_h * (1.0 - fold_k) * 0.3), vec2(w, full_h))));
                        sub.set_clip_rect(slot.intersect(ui.clip_rect()));
                        sub.multiply_opacity(fold_k);
                        sub.spacing_mut().item_spacing.y = 4.0;
                        let mut pick = None;
                        for (k, icon, name) in kinds() {
                            if nav_sub(&mut sub, in_gallery && !self.home && self.kind == k, icon, name, totals[k as usize]).clicked() && fold_k > 0.5 {
                                pick = Some(k);
                            }
                        }
                        if let Some(k) = pick {
                            self.pick_kind(k);
                        }
                    }
                    ui.add_space(6.0);
                    nav_item(ui, &mut self.tab, Tab::Stats, icons::STATS, tr("Statistiques"));
                    // « Paramètres » : d'abord les réglages rapides (comme « Galerie » ouvre sa page)
                    if nav_item(ui, &mut self.tab, Tab::Settings, icons::SETTINGS, tr("Paramètres")) {
                        self.set_cat = SetCat::Quick;
                    }
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                        ui.horizontal(|ui| {
                            ui.add_space(14.0);
                            ui.weak(trf("Version {0}", &[&env!("CARGO_PKG_VERSION")]));
                        });
                        ui.add_space(6.0);
                        let (icon, label) = if self.fullscreen {
                            (icons::EXIT_FULLSCREEN, tr("Quitter le plein écran"))
                        } else {
                            (icons::FULLSCREEN, tr("Plein écran"))
                        };
                        if pill_button(ui, icon, label, "F11").clicked() {
                            self.toggle_fullscreen(ctx);
                        }
                    });
                } else {
                    // menu réduit : une fine colonne d'icônes (onglets + plein écran)
                    ui.vertical_centered(|ui| {
                        if sidebar_icon_button(ui).on_hover_text(tr("Ouvrir le menu (Ctrl+B)")).clicked() {
                            self.sidebar_open = true;
                        }
                    });
                    ui.add_space(18.0);
                    // galerie : sa page, puis les onglets en icônes s'ils sont dépliés (nom et nombre au survol)
                    let totals = self.vis_groups().totals;
                    if icon_button(ui, icons::GALLERY, self.tab == Tab::Gallery && self.home).on_hover_text(tr("Galerie")).clicked() {
                        self.open_home();
                    }
                    let mut pick = None;
                    for (k, icon, name) in kinds().into_iter().filter(|_| self.gal_open) {
                        let on = self.tab == Tab::Gallery && !self.home && self.kind == k;
                        if icon_button(ui, icon, on).on_hover_text(format!("{name} · {}", totals[k as usize])).clicked() {
                            pick = Some(k);
                        }
                    }
                    if let Some(k) = pick {
                        self.pick_kind(k);
                    }
                    ui.add_space(10.0);
                    for (t, icon, name) in [(Tab::Stats, icons::STATS, tr("Statistiques")), (Tab::Settings, icons::SETTINGS, tr("Paramètres"))] {
                        if icon_button(ui, icon, self.tab == t).on_hover_text(name).clicked() {
                            self.tab = t;
                            if t == Tab::Settings {
                                self.set_cat = SetCat::Quick;
                            }
                        }
                    }
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                        let (icon, tip) = if self.fullscreen {
                            (icons::EXIT_FULLSCREEN, tr("Quitter le plein écran"))
                        } else {
                            (icons::FULLSCREEN, tr("Plein écran"))
                        };
                        if icon_button(ui, icon, false).on_hover_text(format!("{tip} (F11)")).clicked() {
                            self.toggle_fullscreen(ctx);
                        }
                    });
                }
                });
            });
        }
        let content = if immersive {
            egui::Frame::none().fill(Color32::BLACK)
        } else {
            egui::Frame::none().fill(pal.win).inner_margin(12.0)
        };
        // palette de commandes : son clavier passe avant les autres raccourcis
        let pending = self.palette_keys(ctx);
        self.run_pending_cmd(ctx, pending);
        self.mouse_back_forward(ctx);

        // changement d'onglet : le contenu apparaît en fondu en remontant
        if self.tab != self.shown_tab {
            self.shown_tab = self.tab;
            self.tab_at = Instant::now();
            if self.tab == Tab::Gallery {
                self.grid_at = Instant::now(); // les miniatures réapparaissent en cascade
            }
        }
        // visionneuse : on note quand on ouvre une capture ou qu'on en change ; au retour à la grille, fondu
        if self.view != self.shown_view {
            if self.view.is_some() {
                self.view_at = Instant::now();
                self.zoom = Default::default(); // chaque capture s'ouvre en entier
            } else {
                self.tab_at = Instant::now();
                // fermeture : l'image rejoint sa miniature (ou rétrécit en s'effaçant si elle n'est pas à l'écran) ;
                // pas quand on part vers une autre page, comme pour les paramètres ou les statistiques
                let quiet = std::mem::take(&mut self.quiet_close);
                if let (false, Some(i), Some(from), Some((p, tex))) = (quiet, self.shown_view, self.view_rect, self.full.as_ref()) {
                    if self.items.get(i).map(|it| &it.path == p).unwrap_or(false) {
                        // sa miniature : cherchée à chaque image dans la grille redessinée (la liste a pu
                        // changer depuis, ou la capture être hors de l'écran : la grille l'y ramène)
                        self.fly = Some(Fly {
                            tex: tex.clone(),
                            from,
                            to: Rect::from_center_size(from.center(), from.size() * 0.6),
                            t0: Instant::now(),
                            closing: true,
                            fade: false,
                            seek: true,
                            idx: i,
                        });
                        self.bring_back = Some(i);
                    }
                }
                self.view_rect = None;
                self.fly_from = None;
            }
            self.shown_view = self.view;
        }
        let tab_k = ease_out(crate::motion::k(self.tab_at, anim::PAGE));
        if tab_k < 1.0 {
            ctx.request_repaint();
        }
        egui::CentralPanel::default().frame(content).show(ctx, |ui| {
            if immersive {
                self.gallery_ui(ui);
                return;
            }
            // la feuille de contenu : un panneau arrondi, comme le menu latéral
            let sheet = ui.max_rect();
            self.sheet_rect = sheet;
            ui.painter().rect_filled(sheet, 18.0, pal.bg);
            let inner = sheet.shrink2(vec2(22.0, 16.0));
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
            // rien ne déborde de la feuille, même si la fenêtre devient très étroite
            ui.set_clip_rect(sheet.intersect(ui.clip_rect()));
            let ui = &mut ui;
            // en-tête des pages : titre à gauche, barre de commandes (Ctrl+K) à droite
            // (pas dans la visionneuse, l'éditeur ni le comparateur, qui ont leur propre barre)
            let busy = self.tab == Tab::Gallery && (self.view.is_some() || self.editor.is_some() || self.compare.is_some());
            if !busy {
                even_row(ui, |ui| {
                    let title = match self.tab {
                        Tab::Gallery => tr("Galerie"),
                        Tab::Stats => tr("Statistiques"),
                        Tab::Settings => tr("Paramètres"),
                    };
                    ui.label(bold_text(title, 22.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let w = ui.available_width().min(300.0);
                        if w > 120.0 && command_bar(ui, w).on_hover_text(tr("Palette de commandes (Ctrl+K)")).clicked() {
                            self.cmd = Some(palette::CmdPalette::new());
                        }
                    });
                });
                ui.add_space(12.0);
            }
            ui.multiply_opacity(tab_k);
            ui.add_space(24.0 * (1.0 - tab_k));
            match self.tab {
            Tab::Gallery => self.gallery_ui(ui),
            Tab::Settings => self.settings_ui(ui),
            Tab::Stats => self.stats_ui(ui),
            }
        });
        if self.tab == Tab::Settings && !immersive {
            self.save_pill(ctx);
        }

        // l'image qui vole entre la miniature et la visionneuse
        if let Some(f) = self.fly.as_mut().filter(|f| f.seek) {
            // retour vers la grille : la miniature telle que la grille vient de la poser ; toujours pas à
            // l'écran peu après (autre onglet, filtre) : l'image rétrécit en s'effaçant
            match self.thumb_rects.get(&f.idx) {
                Some(r) => f.to = *r,
                None if f.t0.elapsed() > Duration::from_millis(150) => {
                    (f.fade, f.seek) = (true, false);
                    self.bring_back = None;
                }
                None => {}
            }
        }
        if let Some(f) = &self.fly {
            let t = crate::motion::k(f.t0, anim::FLY);
            let e = egui::emath::easing::cubic_in_out(t);
            let rect = f.from.lerp_towards(&f.to, e);
            let round = if f.closing { 10.0 * e } else { 10.0 * (1.0 - e) };
            let alpha = if f.fade { 1.0 - e } else { 1.0 };
            let mut shape = egui::epaint::RectShape::filled(rect, round, Color32::from_white_alpha((alpha * 255.0) as u8));
            shape.fill_texture_id = f.tex.id();
            shape.uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("fly")));
            if !f.fade {
                let sh = egui::epaint::Shadow { offset: vec2(0.0, 10.0), blur: 30.0, spread: 0.0, color: Color32::from_black_alpha((120.0 * (1.0 - (2.0 * e - 1.0).abs())) as u8) };
                painter.add(sh.as_shape(rect, round));
            }
            painter.add(shape);
            if t >= 1.0 {
                self.fly = None;
            } else {
                ctx.request_repaint();
            }
        }
        self.palette_ui(ctx);

        // par-dessus tout : l'ancien thème, percé d'un cercle qui grandit depuis le clic
        if let Some((tex, origin, t0)) = &self.reveal {
            let t = crate::motion::k(*t0, anim::REVEAL);
            let e = egui::emath::easing::cubic_in_out(t);
            let screen = ctx.screen_rect();
            let far = [screen.left_top(), screen.right_top(), screen.left_bottom(), screen.right_bottom()]
                .iter()
                .map(|c| c.distance(*origin))
                .fold(0.0_f32, f32::max);
            let r = e * (far + 4.0);
            let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("theme_reveal")));
            painter.add(egui::Shape::mesh(reveal_mesh(tex.id(), screen, *origin, r, far * 1.6 + 200.0)));
            // fin liseré lumineux à la frontière, aux couleurs du nouveau thème
            if r > 1.0 {
                painter.circle_stroke(*origin, r, Stroke::new(2.0_f32, self.shown_acc.gamma_multiply(0.8 * (1.0 - t))));
            }
            if t >= 1.0 {
                self.reveal = None; // la capture est libérée
            } else {
                ctx.request_repaint();
            }
        }
    }
}

/// Toute la fenêtre sauf un disque (centre `c`, rayon `r`), texturée avec la capture de l'écran.
fn reveal_mesh(tex: egui::TextureId, screen: Rect, c: Pos2, r: f32, outer: f32) -> egui::Mesh {
    let mut m = egui::Mesh::with_texture(tex);
    let uv = |p: Pos2| pos2((p.x - screen.min.x) / screen.width(), (p.y - screen.min.y) / screen.height());
    let n = 120u32;
    for i in 0..=n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        let d = vec2(a.cos(), a.sin());
        for p in [c + d * r, c + d * outer] {
            m.vertices.push(egui::epaint::Vertex { pos: p, uv: uv(p), color: Color32::WHITE });
        }
    }
    for i in 0..n {
        let k = 2 * i;
        m.add_triangle(k, k + 1, k + 2);
        m.add_triangle(k + 1, k + 3, k + 2);
    }
    m
}

/// Durées des animations, en secondes.
pub(crate) mod anim {
    /// survol d'un élément (miniature, bouton, menu)
    pub const HOVER: f32 = 0.25;
    /// apparition d'un contenu (miniature, notification, image)
    pub const ENTER: f32 = 0.45;
    /// changement d'onglet ou de rubrique
    pub const PAGE: f32 = 0.38;
    /// ouverture / repli du menu latéral
    pub const SIDEBAR: f32 = 0.35;
    /// décalage entre deux miniatures dans l'apparition en cascade
    pub const STAGGER: f32 = 0.04;
    /// vol d'une capture entre sa miniature et la visionneuse
    pub const FLY: f32 = 0.42;
    /// changement de couleur d'accent (fondu)
    pub const THEME: f32 = 0.4;
    /// changement de thème (cercle qui révèle le nouveau thème)
    pub const REVEAL: f32 = 0.8;
}

/// Une page de l'appli, pour revenir en arrière ou en avant avec les boutons pouce de la souris :
/// l'onglet, et dans la galerie sa page « Galerie » ou le type de captures, dans les paramètres la
/// rubrique.
#[derive(Clone, Copy, PartialEq)]
struct Place {
    tab: Tab,
    home: bool,
    kind: u8,
    cat: SetCat,
}

/// Pages retenues au plus (les plus anciennes sont oubliées).
const PLACES_KEPT: usize = 50;

impl App {
    /// La page affichée (seulement ce qui compte pour son onglet).
    fn place(&self) -> Place {
        let gallery = self.tab == Tab::Gallery;
        Place {
            tab: self.tab,
            home: gallery && self.home,
            kind: if gallery && !self.home { self.kind } else { 0 },
            cat: if self.tab == Tab::Settings { self.set_cat } else { SetCat::Quick },
        }
    }

    /// Boutons pouce de la souris : page précédente (le plus près du poignet) ou suivante, comme dans un
    /// navigateur. Dans la visionneuse ou le comparateur, « précédente » revient à la grille. Rien
    /// pendant l'édition d'une capture (le travail en cours reste à l'abri), quand une fenêtre de
    /// confirmation, une liste ou la palette est ouverte, ou pendant l'enregistrement d'un raccourci.
    fn mouse_back_forward(&mut self, ctx: &egui::Context) {
        // la page actuelle, notée si elle a changé (les pages « suivantes » sont alors oubliées)
        let here = self.place();
        if self.places.get(self.place_at) != Some(&here) {
            self.places.truncate(self.place_at + 1);
            self.places.push(here);
            if self.places.len() > PLACES_KEPT {
                self.places.remove(0);
            }
            self.place_at = self.places.len() - 1;
        }
        let (back, fwd) = ctx.input(|i| (i.pointer.button_pressed(egui::PointerButton::Extra1), i.pointer.button_pressed(egui::PointerButton::Extra2)));
        if !back && !fwd {
            return;
        }
        let busy = self.editor.is_some()
            || self.cmd.is_some()
            || self.confirm_trash.is_some()
            || self.confirm_log
            || self.confirm_uninstall
            || self.show_licenses
            || self.show_welcome
            || self.rename_dlg.is_some()
            || self.old_log.is_some()
            || self.recording.is_some()
            || self.admin_notice.is_some()
            || ctx.memory(|m| m.any_popup_open());
        if busy {
            return;
        }
        if back && (self.view.is_some() || self.compare.is_some()) {
            // la capture ouverte (ou la comparaison) : retour à la grille
            self.view = None;
            self.compare = None;
            self.slideshow = false;
            return;
        }
        let to = match (back, fwd) {
            (true, _) if self.place_at > 0 => self.place_at - 1,
            (false, true) if self.place_at + 1 < self.places.len() => self.place_at + 1,
            _ => return,
        };
        let p = self.places[to];
        self.place_at = to;
        self.view = None;
        self.tab = p.tab;
        match p.tab {
            Tab::Gallery if p.home => self.open_home(),
            Tab::Gallery => self.pick_kind(p.kind),
            Tab::Settings => self.set_cat = p.cat,
            _ => {}
        }
    }
}

/// Captures affichées (indices dans `items`) et leurs groupes par jour.
struct VisGroups {
    vis: Vec<usize>,
    groups: Vec<(String, Vec<usize>)>,
    /// captures de chaque type (1 captures, 2 GIF, 3 vidéos, 4 clips), tous filtres confondus (menu latéral)
    totals: [usize; 5],
}

/// Les favoris suivent leurs fichiers déplacés.
fn follow_favs(favs: &mut HashSet<PathBuf>, moved: &[(PathBuf, PathBuf)]) {
    let mut changed = false;
    for (from, to) in moved {
        if from != to && favs.remove(from) {
            favs.insert(to.clone());
            changed = true;
        }
    }
    if changed {
        save_favs(favs);
    }
}

/// Les onglets de la galerie, dans l'ordre du menu latéral : type, icône, nom.
fn kinds() -> [(u8, &'static str, &'static str); 5] {
    [
        (0, icons::LAYERS, tr("Tout")),
        (1, icons::IMAGE, tr("Captures")),
        (2, icons::GIF, "GIF"),
        (3, icons::VIDEO, tr("Vidéos")),
        (4, icons::CLIP, tr("Clips")),
    ]
}

/// Image qui « vole » entre sa miniature et la visionneuse (ouverture et fermeture).
struct Fly {
    tex: TextureHandle,
    from: Rect,
    to: Rect,
    t0: Instant,
    closing: bool,
    fade: bool, // fermeture sans miniature visible : l'image rétrécit en s'effaçant
    seek: bool, // fermeture : la place de la miniature est cherchée à chaque image (la grille se redessine)
    idx: usize,
}

/// Courbe d'animation : rapide au début, douce à la fin.
pub(crate) fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

/// Barre de titre assortie au thème : mode sombre ou clair, et couleur du fond du thème
/// (la couleur n'est prise en compte que par Windows 11 ; Windows 10 garde sa barre habituelle).
fn title_bar_look(hwnd: isize, dark: bool, bg: Color32) {
    use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE};
    if hwnd == 0 {
        return;
    }
    let h = hwnd as windows_sys::Win32::Foundation::HWND;
    let dark_flag: i32 = dark as i32;
    let c: u32 = bg.r() as u32 | (bg.g() as u32) << 8 | (bg.b() as u32) << 16; // COLORREF : 0x00BBGGRR
    unsafe {
        DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE as u32, &dark_flag as *const i32 as _, 4);
        DwmSetWindowAttribute(h, DWMWA_CAPTION_COLOR as u32, &c as *const u32 as _, 4);
    }
}

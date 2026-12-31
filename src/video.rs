//! Enregistrement vidéo avec OBS (moteur téléchargé à part, voir `obsrt`). Ce code ne tourne que dans
//! la copie `shirokap-video.exe` posée à côté d'OBS, lancée par le tray seulement quand la vidéo sert
//! (replay buffer ou enregistrement en cours) : le tray et la galerie ne chargent jamais OBS
//! (obs.dll n'est chargé qu'au premier appel, voir build.rs).
//!
//! Le tray parle à l'enregistreur par son entrée standard, une commande par ligne :
//! `clip<TAB>titre<TAB>appli` (garder le replay), `rec<TAB>titre<TAB>appli` (démarrer), `stop`, `quit`
//! (ou la fin de l'entrée : le tray s'est arrêté). L'enregistreur répond sur sa sortie standard, par
//! des lignes qui commencent par `@shk ` (voir `say`).
//!
//! Le replay garde les dernières secondes encodées en mémoire (jamais sur le disque) ; un seul
//! encodeur sert au replay et à l'enregistrement. Les fichiers sont écrits sous un nom caché
//! (`.shirokap-…`), puis renommés selon le modèle de nom des captures ; un clip est marqué dans le
//! fichier même (voir `kinds::is_clip`), pas dans son nom.

use crate::common::*;
use crate::vidcfg::{self, Params};
use libobs_simple::sources::windows::{GameCaptureSource, GameCaptureSourceBuilder, MonitorCaptureSourceBuilder, ObsDisplayCaptureMethod, ObsGameCaptureMode};
use libobs_wrapper::{
    capabilities::{EncoderKind, EncoderTypeInfo},
    context::ObsContext,
    data::{
        audio::AudioMixIndex,
        output::{ObsOutputRef, ObsOutputTrait, ObsReplayBufferOutputRef},
        video::ObsVideoInfoBuilder,
        ObsData, ObsDataSetters,
    },
    encoders::{audio::ObsAudioEncoder, video::ObsVideoEncoder},
    enums::ObsLogLevel,
    logger::ObsLogger,
    runtime::ObsRuntime,
    data::object::ObsObjectTrait,
    enums::ObsBoundsType,
    scenes::{ObsSceneItemRef, ObsSceneRef, ObsTransformInfoBuilder, SceneItemTrait},
    sources::ObsSourceBuilder,
    utils::{ObsError, ObsPath, OutputInfo, StartupInfo},
};
use std::{
    fs,
    io::{BufRead, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc, Arc, Mutex,
    },
    time::{Duration, Instant},
};

/// Images de suite qu'OBS n'a pas pu lire à l'écran (voir `Reopen`).
static SCREEN_LOST: AtomicU32 = AtomicU32::new(0);
/// La capture de jeu couvre toute la vidéo : l'écran, derrière, ne se voit pas. Le rouvrir ferait perdre
/// quelques images au jeu pour rien, ça attend la sortie du jeu.
static SCREEN_COVERED: AtomicBool = AtomicBool::new(false);

/// Messages d'OBS : tous dans obs.log (pour comprendre un souci), les erreurs aussi dans le journal de
/// Shirokap. Une ligne qui revient sans cesse (OBS en écrit parfois une à chaque image) est comptée, pas
/// réécrite.
#[derive(Debug, Default)]
struct Logger {
    last: String,
    again: u32,
}

impl ObsLogger for Logger {
    fn log(&mut self, level: ObsLogLevel, msg: String) {
        if msg.contains("gs_duplicator_update_frame: Failed") {
            SCREEN_LOST.fetch_add(1, Ordering::AcqRel);
        }
        if msg == self.last {
            self.again += 1;
            return;
        }
        if self.again > 0 {
            append_log("obs", &format!("[Info] (the line above came back {} more times)", self.again));
        }
        (self.last, self.again) = (msg.clone(), 0);
        append_log("obs", &format!("[{level}] {msg}"));
        // sans gravité : OBS se passe alors de la file temps réel de Windows pour le son (déjà dans obs.log)
        if matches!(level, ObsLogLevel::Error) && !msg.contains("RTWQ setup failed") {
            log(&format!("OBS: {msg}"));
        }
    }
}

/// Une ligne pour le tray (champs séparés par des tabulations).
fn say(msg: &str) {
    let mut out = std::io::stdout();
    let _ = writeln!(out, "@shk {msg}");
    let _ = out.flush();
}

fn err<E: std::fmt::Debug>(what: &str) -> impl Fn(E) -> String + '_ {
    move |e| format!("{what}: {e:?}")
}

/// OBS n'est chargé qu'au premier appel : sans lui à côté de l'exe, on s'arrête avant.
fn obs_here() -> bool {
    self_exe().and_then(|e| Some(e.parent()?.join("obs.dll"))).is_some_and(|p| p.exists())
}

/// OBS démarré : l'écran capturé, sa taille et celle des vidéos.
struct Started {
    ctx: ObsContext,
    mon: display_info::DisplayInfo,
    base: (u32, u32),
    out: (u32, u32),
}

/// Démarre OBS : image de l'écran choisi, à la taille et la cadence demandées.
fn start_obs(p: &Params, monitor: &str) -> Result<Started, String> {
    let _ = fs::create_dir_all(log_dir());
    for f in ["obs.log", "obs.old.log"] {
        let _ = fs::remove_file(log_dir().join(f));
    }
    let monitors = MonitorCaptureSourceBuilder::get_monitors().map_err(err("monitors"))?;
    let primary = monitors.iter().find(|m| m.is_primary).or(monitors.first()).ok_or("no monitor")?;
    let mon = match monitor {
        "primary" => primary,
        "cursor" => {
            let (cx, cy) = cursor_pos();
            monitors.iter().find(|m| cx >= m.x && cx < m.x + m.width as i32 && cy >= m.y && cy < m.y + m.height as i32).unwrap_or(primary)
        }
        // un écran choisi par son nom (« \\.\DISPLAY2 ») ; débranché : l'écran principal
        name => monitors.iter().find(|m| m.name == name).unwrap_or(primary),
    }
    .clone();
    let base = (mon.width.max(2) & !1, mon.height.max(2) & !1);
    let out = vidcfg::out_size(p, base);
    let video = ObsVideoInfoBuilder::new()
        .fps_num(p.fps)
        .fps_den(1)
        .base_width(base.0)
        .base_height(base.1)
        .output_width(out.0)
        .output_height(out.1)
        .build();
    let cfg_dir = data_local_dir().join("obs-config"); // réglages que les modules d'OBS gardent
    let _ = fs::create_dir_all(&cfg_dir);
    let ctx = StartupInfo::new()
        .set_video_info(video)
        .set_module_config_path(ObsPath::new(&cfg_dir.to_string_lossy()))
        .set_logger(Box::<Logger>::default())
        .start()
        .map_err(err("OBS start"))?;
    Ok(Started { ctx, mon, base, out })
}

/// Attend que la carte NVIDIA réponde, une minute au plus. OBS ne la teste qu'une fois, en se chargeant, et lui
/// laisse 2,5 s : au démarrage du PC, elle peut ne pas être prête, et il l'ignore alors jusqu'au prochain
/// lancement de l'enregistreur. On passe donc le même test avant lui. Une commande reçue pendant l'attente
/// l'arrête, et est rendue (« quit » si le tray n'est plus là).
fn wait_nvidia(p: &Params, rx: &mpsc::Receiver<String>) -> Option<String> {
    let expected = vidcfg::wanted(p, &vidcfg::caps()) == Some("nvenc");
    if !expected && p.encoder != "auto" {
        return None;
    }
    let exe = self_exe()?.parent()?.join("obs-nvenc-test.exe");
    let t0 = Instant::now();
    loop {
        use std::os::windows::process::CommandExt;
        let out = std::process::Command::new(&exe).stdin(std::process::Stdio::null()).creation_flags(0x0800_0000).output().ok()?; // CREATE_NO_WINDOW
        let waited = t0.elapsed().as_secs();
        match vidcfg::nvidia_answer(&String::from_utf8_lossy(&out.stdout), expected) {
            vidcfg::Nvidia::Ready => {
                if waited > 2 {
                    log(&format!("video: the NVIDIA card is ready after {waited} s"));
                }
                return None;
            }
            vidcfg::Nvidia::No => return None,
            vidcfg::Nvidia::Wait if waited >= 60 => {
                log(&format!("video: the NVIDIA card did not answer in {waited} s"));
                return None;
            }
            vidcfg::Nvidia::Wait => {}
        }
        match rx.recv_timeout(Duration::from_secs(2)) {
            Ok(cmd) => return Some(cmd),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => return Some("quit".into()),
        }
    }
}

fn video_encoders(ctx: &ObsContext) -> Vec<EncoderTypeInfo> {
    let Ok(caps) = ctx.capabilities() else { return Vec::new() };
    caps.encoders().iter().filter(|e| e.kind() == EncoderKind::Video && !e.is_deprecated() && !e.is_internal()).cloned().collect()
}

/// Note les encodeurs vidéo qu'OBS a trouvés sur ce PC (pour les réglages de la galerie).
fn note_encoders(list: &[EncoderTypeInfo]) {
    let mut out: Vec<(String, String)> = list
        .iter()
        .filter_map(|e| {
            let f = vidcfg::family(e.id());
            (f != "other").then(|| (f.to_string(), e.codec().unwrap_or("").to_string()))
        })
        .collect();
    out.sort();
    out.dedup();
    // la carte NVIDIA est là mais n'a pas répondu : on garde ce qu'on sait d'elle, pour l'attendre et prévenir
    // la prochaine fois aussi
    if !out.iter().any(|(f, _)| f == "nvenc") {
        let old: Vec<_> = vidcfg::caps().into_iter().filter(|(f, _)| f == "nvenc").collect();
        if !old.is_empty() && crate::capture::has_nvidia() {
            out.extend(old);
        }
    }
    vidcfg::save_caps(&out);
}

/// Les encodeurs à essayer, dans l'ordre : ceux de la carte graphique choisie (de la meilleure en
/// « auto » : NVIDIA, AMD, Intel), en H.264 si le codec demandé n'existe pas ici, puis ceux des autres
/// cartes, puis x264 (le processeur) en dernier recours.
fn encoder_candidates(video: &[EncoderTypeInfo], p: &Params) -> Vec<EncoderTypeInfo> {
    let mut out: Vec<EncoderTypeInfo> = Vec::new();
    let fams: &[&str] = if p.encoder == "x264" { &[] } else { &["nvenc", "amf", "qsv"] };
    // (carte, codec) : la carte choisie d'abord, quel que soit le codec, puis les autres
    let mut order: Vec<(&str, &str)> = Vec::new();
    if fams.contains(&p.encoder.as_str()) {
        order.push((p.encoder.as_str(), p.codec.as_str()));
        order.push((p.encoder.as_str(), "h264"));
    }
    for codec in [p.codec.as_str(), "h264"] {
        for &fam in fams {
            order.push((fam, codec));
        }
    }
    for (fam, codec) in order {
        // la version « texture » (l'image reste sur la carte graphique) d'abord
        let mut found: Vec<&EncoderTypeInfo> = video.iter().filter(|e| vidcfg::family(e.id()) == fam && e.codec() == Some(codec)).collect();
        found.sort_by_key(|e| !e.id().contains("tex"));
        for e in found {
            if !out.iter().any(|o| o.id() == e.id()) {
                out.push(e.clone());
            }
        }
    }
    if let Some(x) = video.iter().find(|e| e.id() == "obs_x264") {
        out.push(x.clone());
    }
    out
}

/// Une image clé toutes les 2 secondes dans un enregistrement, toutes les secondes dans le replay : un clip
/// ne peut commencer que par l'une d'elles, et plus elles sont serrées, plus il est près de la durée
/// choisie (pour quelques pour cent de poids en plus).
const KEY_SECS: i64 = 2;
const CLIP_KEY_SECS: i64 = 1;

/// Réglages de l'encodeur : qualité constante (le débit suit ce qui bouge à l'écran), une image clé
/// toutes les `key` secondes.
fn encoder_settings(e: &EncoderTypeInfo, p: &Params, key: i64) -> Result<ObsData, ObsError> {
    let mut s = e.default_settings_mut()?;
    let cq = p.cq as i64;
    s.set_int("keyint_sec", key)?;
    if e.id() == "obs_x264" {
        s.set_string("rate_control", "CRF")?;
        s.set_int("crf", cq)?;
        s.set_string("preset", "veryfast")?;
    } else {
        s.set_string("rate_control", "CQP")?;
        s.set_int("cqp", cq)?;
    }
    if vidcfg::family(e.id()) == "nvenc" {
        // NVENC allégé : sans double passe, sans analyse anticipée ni quantification adaptative. Ce travail
        // en plus prend du temps à la carte graphique ; un jeu qui l'occupe à fond le prive alors de place,
        // l'encodeur prend du retard et des images sautent. La qualité visée (CQP) ne change pas.
        s.set_string("multipass", "disabled")?;
        s.set_bool("lookahead", false)?;
        s.set_bool("adaptive_quantization", false)?;
    }
    Ok(s)
}

struct Rec {
    out: ObsOutputRef,
    /// l'encodeur à lui (replay en cours, encodeur de la carte graphique), lâché après la sortie
    _own: Option<Arc<ObsVideoEncoder>>,
    tmp: PathBuf,
    since: Instant,
    /// arrêt automatique après ce temps
    max: Option<Duration>,
    /// dernière mesure de la place sur le disque
    disk_at: Instant,
    title: String,
    app: String,
}

/// Ni veille ni écran éteint tout seuls (vrai), ou comme d'habitude (faux). Vaut pour ce fil seulement, et
/// Windows l'oublie si l'enregistreur s'arrête.
fn keep_awake(on: bool) {
    use windows_sys::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED};
    unsafe { SetThreadExecutionState(if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED } else { ES_CONTINUOUS }) };
}

struct Recorder {
    ctx: ObsContext,
    _scene: ObsSceneRef,
    venc: Arc<ObsVideoEncoder>,
    /// de quoi refaire le même encodeur (celui d'un enregistrement pendant le replay)
    venc_type: EncoderTypeInfo,
    params: Params,
    /// un encodeur AAC par piste : 1 (mélange), puis 2 (son du PC) et 3 (micro) si séparées
    aenc: Vec<Arc<ObsAudioEncoder>>,
    encoder: String,
    replay: Option<ObsReplayBufferOutputRef>,
    buffer_since: Instant,
    rec: Option<Rec>,
    size: (u32, u32),
    secs: u32,
    reset: bool,
    /// enregistrements faits (nom de chaque sortie d'OBS)
    n_rec: u32,
    /// capture de jeu (si activée)
    game: Option<Game>,
    /// son : sources, volumes, jeu suivi (donné au recorder qui a pu démarrer)
    audio: Option<crate::vaudio::Audio>,
    /// fenêtres à ne jamais filmer (donné lui aussi au recorder qui a pu démarrer)
    privacy: Option<Privacy>,
    /// date des réglages relus en dernier (le son suit leurs changements en direct)
    cfg_at: Option<std::time::SystemTime>,
}

/// Les fenêtres à ne jamais filmer (Paramètres › Confidentialité) : tant que l'une d'elles est active,
/// l'écran est retiré de la scène (la vidéo est noire) et le son coupé si demandé. Dans un fil à part :
/// la boucle de l'enregistreur peut être occupée une seconde ou deux par un clip à écrire. Le replay
/// passe par la même scène : un clip gardé plus tard ne montre pas non plus ces fenêtres.
struct Privacy {
    /// les mots à surveiller, et « couper aussi le son »
    words: Arc<Mutex<(String, bool)>>,
    hidden: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Privacy {
    fn start(cfg: &Config, screen: impl Fn(bool) -> bool + Send + 'static, rt: ObsRuntime) -> Privacy {
        let words = Arc::new(Mutex::new((cfg.blocklist_video.clone(), cfg.blocklist_mute)));
        let (hidden, stop) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let (w, h, s) = (words.clone(), hidden.clone(), stop.clone());
        let thread = std::thread::spawn(move || watch_windows(&w, &h, &s, screen, &rt));
        Privacy { words, hidden, stop, thread: Some(thread) }
    }

    /// Les réglages ont changé : pris en compte tout de suite.
    fn set(&self, cfg: &Config) {
        *self.words.lock().unwrap_or_else(|e| e.into_inner()) = (cfg.blocklist_video.clone(), cfg.blocklist_mute);
    }

    fn hidden(&self) -> bool {
        self.hidden.load(Ordering::Acquire)
    }
}

impl Drop for Privacy {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Quand Windows retire l'écran à OBS d'une certaine façon (vu en entrant dans un jeu en plein écran), OBS
/// écrit une erreur à chaque image et ne rouvre jamais l'écran : la vidéo reste figée jusqu'au prochain
/// démarrage. Retirer l'écran de la scène un instant l'oblige à le rouvrir. Si ça ne tient pas, les essais
/// s'espacent.
#[derive(Default)]
struct Reopen {
    at: Option<Instant>,
    tries: u32,
}

impl Reopen {
    /// `lost` : images perdues depuis la dernière fois. Faut-il rouvrir l'écran maintenant ?
    fn due(&mut self, lost: u32, now: Instant) -> bool {
        let since = self.at.map(|t| now.duration_since(t).as_secs());
        if lost < 10 {
            // une image ou deux : OBS s'en remet seul. Et si l'écran tient depuis 5 s, la dernière réouverture
            // a marché : la prochaine panne sera réparée tout de suite
            if since.is_some_and(|s| s >= 5) {
                self.tries = 0;
            }
            return false;
        }
        if since.is_none_or(|s| s >= 120) {
            self.tries = 0; // un nouvel incident
        } else if since < Some([0, 2, 5, 15, 30][self.tries.min(4) as usize]) {
            return false;
        }
        self.tries += 1;
        self.at = Some(now);
        true
    }
}

/// Windows prévient dès qu'une autre fenêtre passe au premier plan : le fil se réveille aussitôt.
unsafe extern "system" fn front_changed(_: *mut std::ffi::c_void, _: u32, _: *mut std::ffi::c_void, _: i32, _: i32, _: u32, _: u32) {}

/// Le fil de `Privacy`. `screen` montre ou retire l'écran, et dit si c'est fait (sinon, réessayé au tour
/// suivant).
fn watch_windows(words: &Mutex<(String, bool)>, hidden: &AtomicBool, stop: &AtomicBool, screen: impl Fn(bool) -> bool, rt: &ObsRuntime) {
    use windows_sys::Win32::UI::{
        Accessibility::{SetWinEventHook, UnhookWinEvent},
        WindowsAndMessaging::{DispatchMessageW, MsgWaitForMultipleObjectsEx, PeekMessageW, EVENT_SYSTEM_FOREGROUND, MSG, MWMO_INPUTAVAILABLE, PM_REMOVE, QS_ALLINPUT, WINEVENT_OUTOFCONTEXT},
    };
    let hook = unsafe { SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, std::ptr::null_mut(), Some(front_changed), 0, 0, WINEVENT_OUTOFCONTEXT) };
    let mut watched = crate::watched::Watched::default();
    let (mut off, mut muted, mut since) = (false, false, Instant::now());
    let mut reopen = Reopen::default();
    while !stop.load(Ordering::Acquire) {
        let (list, mute) = words.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let want = watched.active(&list);
        hidden.store(want, Ordering::Release);
        if want != off && screen(!want) {
            off = want;
            if want {
                since = Instant::now();
                log("video: picture hidden (a window never to record is active)");
            } else {
                SCREEN_LOST.store(0, Ordering::Release); // remontré : OBS vient de le rouvrir
                log(&format!("video: picture back after {:.1} s", since.elapsed().as_secs_f32()));
            }
        }
        if !off && !SCREEN_COVERED.load(Ordering::Acquire) && reopen.due(SCREEN_LOST.load(Ordering::Acquire), Instant::now()) && screen(false) {
            (off, since) = (true, Instant::now());
            log(&format!("video: Windows took the screen back from OBS, opening it again (try {})", reopen.tries));
            std::thread::sleep(Duration::from_millis(150)); // le temps qu'OBS le ferme (au moins une image)
            continue; // remontré au tour suivant, sauf si une fenêtre à ne jamais filmer est arrivée
        }
        let quiet = want && mute;
        if quiet != muted && mute_all(rt, quiet) {
            muted = quiet;
        }
        // le titre d'une fenêtre change aussi sans qu'on la quitte (un onglet) : regardé 60 fois par
        // seconde, ou rarement quand il n'y a aucun mot à surveiller
        let wait = if list.trim().is_empty() { 250 } else { 15 };
        unsafe {
            MsgWaitForMultipleObjectsEx(0, std::ptr::null(), wait, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            let mut m: MSG = std::mem::zeroed();
            while PeekMessageW(&mut m, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&m);
            }
        }
    }
    if !hook.is_null() {
        unsafe { UnhookWinEvent(hook) };
    }
}

/// Coupe ou rend tout le son des vidéos : celui de la scène entière, quelles que soient ses sources (leurs
/// propres réglages ne changent pas).
fn mute_all(rt: &ObsRuntime, on: bool) -> bool {
    use libobs_wrapper::sys::{obs_get_output_source, obs_source_release, obs_source_set_muted};
    rt.run_with_obs_result(move || unsafe {
        // SAFETY : dans le fil d'OBS ; la scène est retenue le temps de l'appel, puis relâchée
        let s = obs_get_output_source(0);
        if !s.is_null() {
            obs_source_set_muted(s, on);
            obs_source_release(s);
        }
    })
    .is_ok()
}

/// La capture de jeu dans la scène, par-dessus l'écran. Elle ne se montre que quand le jeu est au
/// premier plan, en plein écran sur l'écran filmé : le reste du temps (bureau, autre fenêtre, jeu en
/// fenêtre), la vidéo montre l'écran tel qu'il est. Un jeu en 4:3 (1440×1080, 1024×768…) peut être
/// étiré sur toute la vidéo au lieu d'avoir des bandes noires sur les côtés.
#[derive(Clone)]
struct Game {
    item: ObsSceneItemRef<GameCaptureSource>,
    base: (u32, u32),
    /// l'écran filmé (« \\.\DISPLAY1 »)
    screen: String,
    stretch: bool,
    stretched: bool,
    shown: bool,
    /// programme visé (la capture de jeu ne s'accroche qu'à lui)
    target: Option<String>,
    /// les navigateurs installés ici : en plein écran (une vidéo, F11), ils ne sont pas visés
    browsers: Vec<String>,
}

/// Les navigateurs déclarés à Windows (la liste où il prend le navigateur par défaut) : le nom de leur
/// programme, en minuscules. La capture de jeu essayait sans fin de s'accrocher à celui qui était en
/// plein écran ; la capture de l'écran le filme très bien.
fn browsers() -> Vec<String> {
    use windows_sys::Win32::System::Registry::{RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ};
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain([0]).collect() };
    let mut out: Vec<String> = Vec::new();
    for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        let mut k: HKEY = std::ptr::null_mut();
        unsafe {
            if RegOpenKeyExW(root, wide(r"SOFTWARE\Clients\StartMenuInternet").as_ptr(), 0, KEY_READ, &mut k) != 0 {
                continue;
            }
            for i in 0..64 {
                let (mut name, mut len) = ([0u16; 256], 256u32);
                if RegEnumKeyExW(k, i, name.as_mut_ptr(), &mut len, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) != 0 {
                    break;
                }
                let sub = format!(r"{}\shell\open\command", String::from_utf16_lossy(&name[..(len as usize).min(256)]));
                let (mut buf, mut size) = ([0u16; 1024], 2048u32);
                if RegGetValueW(k, wide(&sub).as_ptr(), std::ptr::null(), RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ, std::ptr::null_mut(), buf.as_mut_ptr() as *mut _, &mut size) == 0 {
                    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                    out.extend(program_of(&String::from_utf16_lossy(&buf[..n])));
                }
            }
            RegCloseKey(k);
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Le programme d'une ligne de commande (« "C:\…\nom.exe" --option »), en minuscules.
fn program_of(cmd: &str) -> Option<String> {
    let cmd = cmd.trim().to_lowercase();
    let end = cmd.find(".exe")? + 4;
    cmd[..end].rsplit(['\\', '/', '"']).next().filter(|s| s.len() > 4).map(str::to_string)
}

/// La fenêtre au premier plan occupe-t-elle tout l'écran filmé (`device`, « \\.\DISPLAY1 »), comme
/// un jeu en plein écran ou en fenêtre sans bordure ? Même règle que la capture de jeu d'OBS : pas une
/// fenêtre agrandie avec bordure, une zone utile de la taille de l'écran (dans sa définition du moment :
/// un jeu en plein écran exclusif peut la changer) ; et pas le bureau, qui couvre aussi l'écran.
pub(crate) fn fullscreen_window(device: &str) -> Option<isize> {
    use windows_sys::Win32::{
        Foundation::RECT,
        Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFOEXW, MONITOR_DEFAULTTONEAREST},
        UI::WindowsAndMessaging::{GetClientRect, GetForegroundWindow, GetWindowLongPtrW, GWL_STYLE, WS_BORDER, WS_MAXIMIZE},
    };
    unsafe {
        let w = GetForegroundWindow();
        if w.is_null() {
            return None;
        }
        // le bureau, la barre des tâches et les écrans de Windows qui couvrent tout ne sont pas des jeux
        if crate::watched::is_shell(w as isize) {
            return None;
        }
        let style = GetWindowLongPtrW(w, GWL_STYLE) as u32;
        if style & WS_MAXIMIZE != 0 && style & WS_BORDER != 0 {
            return None; // fenêtre ordinaire agrandie
        }
        // l'écran de la fenêtre : celui qu'on filme ?
        let mut mi: MONITORINFOEXW = std::mem::zeroed();
        mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut mi as *mut MONITORINFOEXW as *mut _) == 0 {
            return None;
        }
        let len = mi.szDevice.iter().position(|&c| c == 0).unwrap_or(mi.szDevice.len());
        if String::from_utf16_lossy(&mi.szDevice[..len]) != device {
            return None;
        }
        let mut cr: RECT = std::mem::zeroed();
        if GetClientRect(w, &mut cr) == 0 {
            return None;
        }
        let m = mi.monitorInfo.rcMonitor;
        (cr.right - cr.left == m.right - m.left && cr.bottom - cr.top == m.bottom - m.top).then_some(w as isize)
    }
}

impl Game {
    /// À chaque tour de l'enregistreur : le jeu au premier plan en plein écran sur l'écran filmé (jamais
    /// Shirokap, un navigateur ni les écrans de Windows), la capture de jeu visée sur lui, montrée ou
    /// non, le 4:3 étiré ou non. `hidden` : une fenêtre à ne jamais filmer est active.
    fn tick(&mut self, hidden: bool) {
        let found = fullscreen_window(&self.screen).and_then(crate::vaudio::window_spec).filter(|(_, exe, _)| !self.browsers.contains(&exe.to_lowercase()));
        if let Some((_, exe, spec)) = &found {
            if self.target.as_deref() != Some(exe.as_str()) {
                self.aim(exe, spec);
            }
        }
        let show = found.is_some() && !hidden;
        if show != self.shown && self.item.set_visible(show).is_ok() {
            self.shown = show;
        }
        if show {
            self.fit();
        }
        SCREEN_COVERED.store(self.shown && self.covers(), Ordering::Release);
    }

    /// Le jeu est-il accroché, et son image remplit-elle toute la vidéo (pas de bandes sur les côtés) ?
    fn covers(&self) -> bool {
        let (w, h) = self.size();
        h > 0 && (self.stretched || (w as f64 / h as f64 - self.base.0 as f64 / self.base.1 as f64).abs() < 0.01)
    }

    /// Vise ce programme. La capture de jeu ne s'accroche ainsi qu'au jeu choisi ici : en « tout plein
    /// écran », OBS s'accrochait aussi à la galerie de Shirokap en plein écran (son code injecté dans
    /// l'OpenGL de la galerie la faisait planter).
    fn aim(&mut self, exe: &str, spec: &str) {
        let src = self.item.inner_source();
        let ok = ObsData::new(src.runtime().clone()).ok().is_some_and(|mut s| {
            s.set_string("capture_mode", "window").is_ok()
                && s.set_string("window", spec).is_ok()
                && s.set_int("priority", 2).is_ok() // le programme compte, pas le titre de la fenêtre
                && src.update_settings(s).is_ok()
        });
        if ok {
            log(&format!("video: game capture aimed at {exe}"));
            self.target = Some(exe.to_string());
        }
    }

    /// Taille de l'image du jeu accroché (0 × 0 tant qu'aucun jeu ne l'est).
    fn size(&self) -> (u32, u32) {
        let src = self.item.inner_source();
        let h = src.__native_handle();
        let rt = src.runtime().clone();
        rt.run_with_obs_result(move || unsafe {
            // SAFETY : la source reste vivante tant que la scène la garde (et `h` la retient)
            let p = h.raw_ptr_unchecked();
            (libobs_wrapper::sys::obs_source_get_width(p), libobs_wrapper::sys::obs_source_get_height(p))
        })
        .unwrap_or((0, 0))
    }

    /// Étire un jeu en 4:3 sur toute la vidéo, garde les proportions des autres.
    fn fit(&mut self) {
        if !self.stretch {
            return;
        }
        let (w, h) = self.size();
        let want = h > 0 && ((w as f64 / h as f64) - 4.0 / 3.0).abs() < 0.1;
        if want != self.stretched {
            let bounds = if want { ObsBoundsType::Stretch } else { ObsBoundsType::ScaleInner };
            if self.item.set_transform_info(&ObsTransformInfoBuilder::new().set_bounds_type(bounds).build(self.base.0, self.base.1)).is_ok() {
                self.stretched = want;
                log(&format!("video: game {w}x{h}, {}", if want { "stretched to the whole video" } else { "kept in proportion" }));
            }
        }
    }
}

impl Recorder {
    fn start(cfg: &Config, buffer: bool) -> Result<Recorder, String> {
        let p = vidcfg::params(cfg);
        let Started { mut ctx, mon, base, out: size } = start_obs(&p, &cfg.video_monitor)?;
        let encoders = video_encoders(&ctx);
        note_encoders(&encoders);
        let mut scene = ctx.scene("main", Some(0)).map_err(err("scene"))?;
        let mut game = None;
        let screen = ctx
            .source_builder::<MonitorCaptureSourceBuilder, _>("screen")
            .map_err(err("screen"))?
            .set_monitor(&mon)
            .set_capture_cursor(cfg.video_cursor)
            // écran en HDR : les couleurs comme on les voit. Sinon OBS assombrit tout pour garder de la place aux
            // lumières très fortes (le blanc devenait gris). Sans HDR, ça ne change rien.
            .set_force_sdr(cfg.video_true_colors)
            // « Auto » comme dans OBS : DXGI, sauf sur un portable à deux cartes graphiques. Sans ça, la
            // bibliothèque garde Windows Graphics Capture, qui cache le curseur dans certains jeux en
            // plein écran (pas seulement dans la vidéo : à l'écran aussi)
            .set_capture_method(ObsDisplayCaptureMethod::MethodAuto)
            .add_to_scene(&mut scene)
            .map_err(err("screen"))?;
        // toujours l'écran entier dans la vidéo, même si sa définition change en cours de route (la taille de la
        // vidéo, elle, est fixée au lancement)
        let _ = screen.set_transform_info(&ObsTransformInfoBuilder::new().build(base.0, base.1));
        // avant le premier encodeur : même le début du replay ne montre pas une fenêtre à ne jamais filmer
        let mut privacy = Some(Privacy::start(cfg, move |on| screen.set_visible(on).is_ok(), ctx.runtime().clone()));
        if cfg.video_game {
            // capture de jeu par-dessus l'écran : elle prend la place quand un jeu plein écran tourne
            let item = ctx
                .source_builder::<GameCaptureSourceBuilder, _>("game")
                .map_err(err("game"))?
                // une fenêtre précise, choisie à chaque tour (`Game::aim`) ; aucune tant qu'aucun jeu n'est là
                .set_capture_mode(ObsGameCaptureMode::CaptureSpecificWindow)
                .set_capture_cursor(cfg.video_cursor)
                .add_to_scene(&mut scene)
                .map_err(err("game"))?;
            let _ = item.set_transform_info(&ObsTransformInfoBuilder::new().build(base.0, base.1));
            game = Some(Game { item, base, screen: mon.name.clone(), stretch: cfg.video_stretch, stretched: false, shown: true, target: None, browsers: browsers() });
        }
        // son : une piste AAC par mélange (1 seule, ou 3 avec les pistes séparées), puis les sources
        let caps = ctx.capabilities().map_err(err("capabilities"))?;
        let aac = caps.select_audio_encoder().codec("aac").best_available().cloned().ok_or("no AAC encoder")?;
        let mut aenc = Vec::new();
        for mix in 0..if cfg.video_tracks { 3 } else { 1 } {
            let mut a_set = aac.default_settings_mut().map_err(err("aac"))?;
            let _ = a_set.set_int("bitrate", 160);
            let name = if mix == 0 { "aac".to_string() } else { format!("aac{}", mix + 1) };
            aenc.push(ctx.create_audio_encoder_for_mix(&aac, name, Some(a_set), AudioMixIndex::new(mix).map_err(err("mix"))?).map_err(err("aac"))?);
        }
        let mut audio = crate::vaudio::Audio::new(scene.clone(), cfg.video_tracks, mon.name.clone());
        audio.apply(&crate::vaudio::AudioCfg::of(cfg));
        let mut audio = Some(audio);
        let mut last = String::from("no video encoder");
        for e in encoder_candidates(&encoders, &p) {
            let settings = encoder_settings(&e, &p, if buffer { CLIP_KEY_SECS } else { KEY_SECS }).map_err(err("encoder settings"))?;
            let venc = match ctx.create_video_encoder(&e, "video", Some(settings)) {
                Ok(v) => v,
                Err(x) => {
                    last = format!("{}: {x:?}", e.id());
                    log(&format!("video: encoder {} unavailable: {x:?}", e.id()));
                    continue;
                }
            };
            let mut r = Recorder {
                ctx: ctx.clone(),
                _scene: scene.clone(),
                venc,
                venc_type: e.clone(),
                params: p.clone(),
                aenc: aenc.clone(),
                encoder: e.id().to_string(),
                replay: None,
                buffer_since: Instant::now(),
                rec: None,
                size,
                secs: cfg.video_buffer_secs.clamp(5, 1200),
                reset: cfg.video_buffer_reset,
                n_rec: 0,
                game: game.clone(),
                audio: None,
                privacy: None,
                cfg_at: fs::metadata(config_path()).and_then(|m| m.modified()).ok(),
            };
            if !buffer {
                r.audio = audio.take();
                r.privacy = privacy.take();
                return Ok(r);
            }
            // l'encodeur ne démarre vraiment qu'avec la première sortie : un échec fait passer au suivant
            match r.start_buffer(cfg) {
                Ok(()) => {
                    r.audio = audio.take();
                    r.privacy = privacy.take();
                    return Ok(r);
                }
                Err(x) => {
                    last = format!("{}: {x}", e.id());
                    log(&format!("video: encoder {} failed to start: {x}", e.id()));
                }
            }
        }
        Err(last)
    }

    fn start_buffer(&mut self, cfg: &Config) -> Result<(), String> {
        let dir = PathBuf::from(&cfg.save_dir);
        let _ = fs::create_dir_all(&dir);
        let mut s = self.ctx.data().map_err(err("data"))?;
        (|| {
            // le replay se vide par le début, d'une image clé à la suivante : à la durée choisie pile, un clip
            // était toujours un peu plus court (1:59 pour 2 minutes). Avec un bloc de réserve, il fait au
            // moins cette durée, et moins d'une seconde de plus.
            s.set_int("max_time_sec", self.secs as i64 + CLIP_KEY_SECS)?;
            s.set_int("max_size_mb", cfg.video_buffer_mb.clamp(50, 16000) as i64)?;
            s.set_string("directory", dir.to_string_lossy().to_string())?;
            s.set_string("format", ".shirokap-clip-%CCYY%MM%DD-%hh%mm%ss")?;
            s.set_string("extension", "mp4")?;
            s.set_bool("allow_spaces", false)?;
            Ok::<(), ObsError>(())
        })()
        .map_err(err("replay settings"))?;
        let out = self.ctx.replay_buffer(OutputInfo::new("replay_buffer", "replay", Some(s), None)).map_err(err("replay"))?;
        out.set_video_encoder(self.venc.clone()).map_err(err("replay"))?;
        for (i, a) in self.aenc.iter().enumerate() {
            out.set_audio_encoder(a.clone(), i).map_err(err("replay"))?;
        }
        out.start().map_err(err("replay start"))?;
        self.buffer_since = Instant::now();
        self.replay = Some(out);
        Ok(())
    }

    /// Garde le replay dans un clip. Renvoie le fichier et sa durée (à peu près).
    /// Garde le replay dans un clip : fichier, vraie durée (s), et durée attendue.
    fn clip(&mut self, title: &str, app: &str) -> Result<(PathBuf, u64, u64), String> {
        let replay = self.replay.as_ref().ok_or("replay is off")?;
        let asked = self.buffer_since.elapsed().as_secs().min(self.secs as u64);
        let saved = replay.save_buffer().map_err(err("save"))?;
        let cfg = Config::load(); // dossier et modèle de nom actuels
        let dst = capture_path(&cfg, title, app, crate::kinds::CLIP, "mp4", self.size, &[]).ok_or("no destination")?;
        // marqué comme clip (dans le fichier, pas dans son nom) une fois qu'OBS l'a fermé, sous un nom
        // caché, avant d'apparaître dans la galerie
        let ready = dst.with_file_name(format!(".shirokap-ready-{}.mp4", std::process::id()));
        move_file(&saved, &ready)?;
        if let Err(e) = mark_clip(&ready) {
            log(&format!("video: clip not marked ({e})"));
        }
        move_file(&ready, &dst)?;
        crate::vdec::make_thumb(&dst); // vignette prête pour la galerie
        // la vraie durée, notée avec la vignette : le replay peut avoir oublié ses secondes les plus anciennes
        let secs = crate::vdec::duration(&dst).map_or(asked, vidcfg::whole);
        if self.reset {
            // le replay repart de zéro : le prochain clip ne reprendra pas celui-ci
            let _ = replay.stop();
            match replay.start() {
                Ok(()) => self.buffer_since = Instant::now(),
                Err(e) => {
                    // le clip est gardé ; sans replay, l'enregistreur s'arrête et le tray le relance
                    log(&format!("video: replay restart failed: {e:?}"));
                    self.replay = None;
                }
            }
        }
        Ok((dst, secs, asked))
    }

    fn start_rec(&mut self, cfg: &Config, title: &str, app: &str) -> Result<(), String> {
        if self.rec.is_some() {
            return Ok(());
        }
        let dir = PathBuf::from(&cfg.save_dir);
        let _ = fs::create_dir_all(&dir);
        let tmp = dir.join(format!(".shirokap-rec-{}.mp4", chrono::Local::now().format("%Y%m%d-%H%M%S")));
        self.n_rec += 1;
        let since = Instant::now();
        // replay en cours : son encodeur ne fait une image clé (par où un fichier doit commencer) que toutes
        // les 2 s, et l'enregistrement qui le partage commençait à la suivante, jusqu'à 2 s après l'appui.
        // Un encodeur à lui commence par une image clé, tout de suite. Seulement sur la carte graphique (une
        // puce à part, presque sans effet sur un jeu) : deux encodages à la fois doubleraient le travail du
        // processeur. S'il ne démarre pas, l'enregistrement partage celui du replay, comme avant.
        let own = if self.replay.is_some() && vidcfg::family(&self.encoder) != "x264" {
            let made = encoder_settings(&self.venc_type, &self.params, KEY_SECS).map_err(|e| format!("{e:?}")).and_then(|s| self.ctx.create_video_encoder(&self.venc_type, format!("video_rec{}", self.n_rec), Some(s)).map_err(|e| format!("{e:?}")));
            match made {
                Ok(v) => Some(v),
                Err(e) => {
                    log(&format!("video: recording shares the replay's encoder (own encoder not created: {e})"));
                    None
                }
            }
        } else {
            None
        };
        let name = format!("record{}", self.n_rec);
        let (out, own) = match own {
            Some(v) => match self.mp4_output(&name, &tmp, v.clone()) {
                Ok(out) => {
                    log("video: recording with its own encoder (starts at once)");
                    (out, Some(v))
                }
                Err(e) => {
                    log(&format!("video: own encoder did not start ({e}), recording shares the replay's"));
                    drop(v);
                    let _ = fs::remove_file(&tmp);
                    (self.mp4_output(&format!("{name}b"), &tmp, self.venc.clone())?, None)
                }
            },
            None => (self.mp4_output(&name, &tmp, self.venc.clone())?, None),
        };
        if cfg.video_awake {
            keep_awake(true);
        }
        let max = (cfg.video_rec_max > 0).then(|| Duration::from_secs(cfg.video_rec_max as u64 * 60));
        self.rec = Some(Rec { out, _own: own, tmp, since, max, disk_at: since, title: title.to_string(), app: app.to_string() });
        Ok(())
    }

    /// Sortie MP4 « hybride » d'OBS : le fichier reste lisible même si le PC s'arrête en route.
    fn mp4_output(&mut self, name: &str, path: &Path, venc: Arc<ObsVideoEncoder>) -> Result<ObsOutputRef, String> {
        let mut s = self.ctx.data().map_err(err("data"))?;
        s.set_string("path", path.to_string_lossy().to_string()).map_err(err("path"))?;
        let out = self.ctx.output(OutputInfo::new("mp4_output", name, Some(s), None)).map_err(err("output"))?;
        out.set_video_encoder(venc).map_err(err("output"))?;
        for (i, a) in self.aenc.iter().enumerate() {
            out.set_audio_encoder(a.clone(), i).map_err(err("output"))?;
        }
        out.start().map_err(err("output start"))?;
        Ok(out)
    }

    /// Arrête l'enregistrement en cours ; renvoie le fichier et sa durée. Arrêté très vite après le
    /// départ, il continue jusqu'à `MIN_REC` : avant, l'encodeur n'a encore rien sorti et le fichier
    /// serait illisible.
    fn stop_rec(&mut self) -> Option<Result<(PathBuf, u64), String>> {
        let rec = self.rec.take()?;
        let left = MIN_REC.saturating_sub(rec.since.elapsed());
        if !left.is_zero() {
            log(&format!("video: recording stopped after {} ms, kept going to {} ms", rec.since.elapsed().as_millis(), MIN_REC.as_millis()));
            std::thread::sleep(left);
        }
        let secs = rec.since.elapsed().as_secs();
        let _ = rec.out.stop();
        keep_awake(false);
        drop(rec.out);
        drop(rec._own); // (OBS ne le détruit qu'une fois arrêté)
        let cfg = Config::load();
        let res = capture_path(&cfg, &rec.title, &rec.app, crate::kinds::VIDEO, "mp4", self.size, &[]).ok_or_else(|| "no destination".to_string());
        Some(res.and_then(|dst| {
            move_file(&rec.tmp, &dst)?;
            // la vignette sert aussi de vérification : un enregistrement court qu'on ne peut pas lire
            // n'est pas gardé (une longue vidéo l'est toujours, au cas où seule la vignette échoue)
            if !crate::vdec::make_thumb(&dst) && secs < 10 {
                let _ = fs::remove_file(&dst);
                return Err(TOO_SHORT.to_string());
            }
            Ok((dst, secs))
        }))
    }

    /// L'arrêt automatique (Paramètres › Vidéo) est-il atteint ?
    fn rec_over(&self) -> bool {
        self.rec.as_ref().is_some_and(|r| r.max.is_some_and(|m| r.since.elapsed() >= m))
    }

    /// Reste-t-il trop peu de place pour continuer ? Mesuré toutes les 10 s.
    fn rec_disk_full(&mut self) -> bool {
        let Some(rec) = self.rec.as_mut().filter(|r| r.disk_at.elapsed() >= Duration::from_secs(10)) else { return false };
        rec.disk_at = Instant::now();
        disk_space(&rec.tmp).is_some_and(|(free, _)| disk_full(free))
    }

    /// L'enregistrement s'est-il arrêté tout seul (disque plein, encodeur perdu) ?
    fn rec_died(&self) -> bool {
        self.rec.as_ref().is_some_and(|r| !r.out.is_active().unwrap_or(false))
    }

    /// Le son et les fenêtres à ne jamais filmer suivent les réglages en direct (relus quand le fichier
    /// change) ; le son suit aussi le jeu au premier plan.
    fn sound_tick(&mut self) {
        let at = fs::metadata(config_path()).and_then(|m| m.modified()).ok();
        if at != self.cfg_at {
            self.cfg_at = at;
            let cfg = Config::load();
            if let Some(a) = self.audio.as_mut() {
                a.apply(&crate::vaudio::AudioCfg::of(&cfg));
            }
            if let Some(p) = &self.privacy {
                p.set(&cfg);
            }
        }
        if let Some(a) = self.audio.as_mut() {
            a.tick();
        }
    }

    fn shutdown(mut self) {
        if let Some(r) = self.stop_rec() {
            report_rec(r);
        }
        if let Some(r) = self.replay.take() {
            let _ = r.stop();
        }
        self.privacy = None; // en dernier : jusqu'au bout, rien de ces fenêtres n'est filmé
    }
}

/// Le fichier attend un instant d'être libéré par OBS, puis prend sa place définitive.
fn move_file(src: &Path, dst: &Path) -> Result<(), String> {
    let mut last = String::new();
    for _ in 0..50 {
        match fs::rename(src, dst) {
            Ok(()) => return Ok(()),
            Err(e) => last = e.to_string(),
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(format!("{} -> {}: {last}", src.display(), dst.display()))
}

/// Avec plusieurs pistes audio, seule la première (le mélange) reste celle que les lecteurs jouent.
fn mix_first(p: &Path) {
    match crate::mp4tracks::first_audio_only(p) {
        Ok(0) => {}
        Ok(n) => log(&format!("video: {n} extra audio tracks set as not played by default")),
        Err(e) => log(&format!("video: audio tracks not adjusted ({e})")),
    }
}

/// Durée minimale d'un enregistrement.
const MIN_REC: Duration = Duration::from_millis(2000);
/// Erreur d'un enregistrement trop court pour être lu (annoncé à part : « error\tshort »).
const TOO_SHORT: &str = "too short, unreadable file removed";

fn report_rec(r: Result<(PathBuf, u64), String>) {
    match r {
        Err(e) if e == TOO_SHORT => {
            log(&format!("video: recording failed: {e}"));
            say("error\tshort");
        }
        Ok((p, secs)) => {
            mix_first(&p);
            log(&format!("video: recording saved: {} ({secs} s)", p.display()));
            say(&format!("rec\t{}\t{secs}\t{}", p.display(), file_size(&p)));
        }
        Err(e) => {
            log(&format!("video: recording failed: {e}"));
            say(&format!("error\trec\t{e}"));
        }
    }
}

fn file_size(p: &Path) -> u64 {
    fs::metadata(p).map(|m| m.len()).unwrap_or(0)
}

/// Fichiers cachés laissés par un enregistrement interrompu (PC éteint, plantage) : ils restent
/// lisibles, on leur donne un vrai nom pour qu'ils apparaissent avec les autres.
fn recover(cfg: &Config) {
    for e in crate::kinds::folders(Path::new(&cfg.save_dir)).iter().filter_map(|(d, _)| fs::read_dir(d).ok()).flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with(".shirokap-") && name.ends_with(".mp4") && e.metadata().is_ok_and(|m| m.len() > 0) {
            let clip = name.starts_with(".shirokap-clip") || name.starts_with(".shirokap-ready");
            if clip {
                let _ = mark_clip(&e.path());
            }
            if let Some(dst) = capture_path(cfg, "Shirokap", "shirokap", if clip { crate::kinds::CLIP } else { crate::kinds::VIDEO }, "mp4", (0, 0), &[]) {
                if fs::rename(e.path(), &dst).is_ok() {
                    mix_first(&dst);
                    log(&format!("video: recovered {}", dst.display()));
                }
            }
        }
    }
}

/// L'enregistreur : `--recorder [buffer] [rec]`, lancé par le tray, jusqu'à `quit`.
pub fn run_recorder(args: Vec<String>) {
    if !obs_here() {
        log("video: OBS is not next to this exe");
        std::process::exit(3);
    }
    unsafe {
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetPriorityClass, ABOVE_NORMAL_PRIORITY_CLASS};
        // comme OBS : un jeu qui occupe tout le processeur ne doit pas faire sauter d'images
        SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS);
    }
    // moteur installé par une version précédente : les fichiers ajoutés depuis, en arrière-plan
    // (utiles au prochain démarrage)
    std::thread::spawn(crate::obsrt::complete);
    let cfg = Config::load();
    let buffer = args.iter().any(|a| a == "buffer");
    recover(&cfg);
    // commandes du tray, lues dans un fil à part ; la fin de l'entrée vaut « quit »
    let (tx, rx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(l) = line else { break };
            if tx.send(l).is_err() {
                return;
            }
        }
        let _ = tx.send("quit".into());
    });
    let p = vidcfg::params(&cfg);
    let wanted = vidcfg::wanted(&p, &vidcfg::caps());
    // sans replay, un enregistrement est déjà demandé : il part tout de suite
    let mut first = if buffer { wait_nvidia(&p, &rx) } else { None };
    if first.as_deref().is_some_and(|c| c.trim() == "quit") {
        log("video: recorder stopped before starting");
        std::process::exit(0);
    }
    let mut r = match Recorder::start(&cfg, buffer) {
        Ok(r) => r,
        Err(e) => {
            log(&format!("video: could not start: {e}"));
            say(&format!("error\tstart\t{e}"));
            std::process::exit(2);
        }
    };
    log(&format!("video: recorder ready with {} ({}x{}, replay {})", r.encoder, r.size.0, r.size.1, if buffer { "on" } else { "off" }));
    say(&format!("ready\t{}", r.encoder));
    // jamais en silence sur une autre carte que celle attendue
    let used = vidcfg::family(&r.encoder);
    if let Some(w) = wanted.filter(|w| *w != used) {
        log(&format!("video: {} was expected but is not available, using {} instead", vidcfg::card_name(w), vidcfg::card_name(used)));
        say(&format!("instead\t{w}\t{used}"));
    }
    loop {
        let cmd = match first.take().map_or_else(|| rx.recv_timeout(Duration::from_millis(200)), Ok) {
            Ok(c) => c,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let Some(g) = r.game.as_mut() {
                    g.tick(r.privacy.as_ref().is_some_and(|p| p.hidden())); // jeu au premier plan ou non ; un jeu en 4:3 vient peut-être d'être accroché
                }
                r.sound_tick();
                let (over, full) = (r.rec_over(), r.rec_disk_full());
                if over || full || r.rec_died() {
                    if let Some(res) = r.stop_rec() {
                        let why = if over { "reached the time limit set" } else if full { "was stopped: the disk is almost full" } else { "stopped by itself" };
                        log(&format!("video: the recording {why}"));
                        report_rec(res);
                        if full {
                            say("full"); // après l'enregistrement : c'est cette notification qui reste
                        }
                    }
                }
                continue;
            }
            Err(_) => break,
        };
        let parts: Vec<&str> = cmd.split('\t').collect();
        let (title, app) = (parts.get(1).copied().unwrap_or(""), parts.get(2).copied().unwrap_or(""));
        match parts[0].trim() {
            "clip" => match r.clip(title, app) {
                Ok((p, secs, asked)) => {
                    mix_first(&p);
                    let full = secs + 2 < asked; // mémoire du replay pleine
                    log(&format!("video: clip saved: {} ({secs} s)", p.display()));
                    if full {
                        log(&format!("video: the replay memory was full, {secs} s kept out of {asked} s"));
                    }
                    say(&format!("clip\t{}\t{secs}\t{}\t{}", p.display(), file_size(&p), full as u8));
                    if buffer && r.replay.is_none() && r.rec.is_none() {
                        break; // le replay n'a pas pu repartir : le tray relancera l'enregistreur
                    }
                }
                Err(e) => {
                    log(&format!("video: clip failed: {e}"));
                    say(&format!("error\tclip\t{e}"));
                }
            },
            "rec" => match r.start_rec(&Config::load(), title, app) {
                Ok(()) => say("recording"),
                Err(e) => {
                    log(&format!("video: recording failed to start: {e}"));
                    say(&format!("error\trec\t{e}"));
                }
            },
            "stop" => {
                if let Some(res) = r.stop_rec() {
                    report_rec(res);
                }
            }
            "quit" => break,
            _ => {}
        }
    }
    r.shutdown();
    log("video: recorder stopped");
    std::process::exit(0);
}

/// Test du moteur : `secs` secondes de l'écran choisi dans `path` (MP4), avec les réglages vidéo en
/// cours. Quitte avec le code 0 si le fichier est écrit, 2 sinon (la raison est dans le journal).
pub fn run_test(path: String, secs: u64) {
    if !obs_here() {
        log("video test: OBS is not next to this exe");
        std::process::exit(3);
    }
    let res = (|| {
        let cfg = Config::load();
        let mut r = Recorder::start(&cfg, false)?;
        let _ = fs::write(log_dir().join("video-test.txt"), &r.encoder);
        log(&format!("video test: recording with {} ({}x{})", r.encoder, r.size.0, r.size.1));
        let tmp = PathBuf::from(&path);
        let venc = r.venc.clone();
        let out = r.mp4_output("test", &tmp, venc)?;
        std::thread::sleep(Duration::from_secs(secs));
        out.stop().map_err(err("stop"))?;
        drop(out);
        for _ in 0..50 {
            if file_size(&tmp) > 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        match file_size(&tmp) {
            0 => Err("empty file".to_string()),
            n => Ok(n),
        }
    })();
    match res {
        Ok(size) => {
            log(&format!("video test ok: {path} ({size} bytes)"));
            std::process::exit(0);
        }
        Err(e) => {
            log(&format!("video test failed: {e}"));
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lost_screen_is_opened_again() {
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        let mut r = Reopen::default();
        assert!(!r.due(3, t0)); // une image ou deux : rien à faire
        assert!(r.due(10, t0)); // figé : tout de suite
        // si ça ne tient pas, de moins en moins souvent
        let tries: Vec<u64> = (1..=100).filter(|s| r.due(500, at(*s))).collect();
        assert_eq!(tries, [2, 7, 22, 52, 82]);
        // réparé, l'écran tient, puis se reperd quelques secondes après : de nouveau tout de suite
        let mut r = Reopen::default();
        assert!(r.due(10, t0) && !r.due(0, at(6)) && r.due(10, at(7)) && !r.due(1, at(13)) && r.due(10, at(14)));
        // bien plus tard, un nouvel incident : pareil
        assert!(r.due(10, at(1000)) && r.tries == 1);
    }
}

//! Son des vidéos, dans l'enregistreur : le son du PC (ou seulement celui du jeu en plein écran), le
//! micro, leurs volumes et la réduction de bruit du micro. Tout se règle en direct (l'enregistreur
//! relit les réglages quand ils changent) : le replay buffer continue sans repartir de zéro. Seul le
//! choix des pistes séparées demande de le relancer (d'autres encodeurs).
//!
//! Pistes : la 1 mélange tout (c'est celle que les lecteurs jouent) ; avec « pistes séparées », la 2
//! garde seulement le son du PC et la 3 seulement le micro.

use crate::common::*;
use libobs_wrapper::{
    data::{
        audio::{AudioMixMask, LinearVolume},
        object::ObsObjectTrait,
        ObsData, ObsDataSetters,
    },
    scenes::{ObsSceneItemRef, ObsSceneRef},
    signals::SignalReceiver,
    sources::{ObsFaderScale, ObsFilterRef, ObsPeakMeterType, ObsSourceAudioExt, ObsSourceRef, ObsSourceTrait, ObsVolumeMeter, VolumeMeterFrame},
};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// Réglages du son, tels qu'ils comptent pour l'enregistreur.
#[derive(Clone, PartialEq)]
pub struct AudioCfg {
    pc: bool,
    game_only: bool,
    pc_vol: u32,
    mic: bool,
    mic_dev: String,
    mic_vol: u32,
    noise: bool,
}

impl AudioCfg {
    pub fn of(c: &Config) -> AudioCfg {
        AudioCfg {
            pc: c.video_audio,
            game_only: c.video_audio_game,
            pc_vol: c.video_audio_vol.min(200),
            mic: c.video_mic,
            mic_dev: if c.video_mic_device.is_empty() { "default".into() } else { c.video_mic_device.clone() },
            mic_vol: c.video_mic_vol.min(200),
            noise: c.video_mic_noise,
        }
    }
}

type Item = ObsSceneItemRef<ObsSourceRef>;

/// Le micro dans la scène, avec son filtre anti-bruit s'il en a un.
struct Mic {
    item: Item,
    dev: String,
    noise: bool,
    _filter: Option<ObsFilterRef>,
}

/// Le son du jeu : la source qui écoute un seul programme, et le programme suivi (son nom, sa fenêtre).
struct App {
    item: Item,
    target: Option<(String, isize)>,
}

pub struct Audio {
    scene: ObsSceneRef,
    tracks: bool,
    cfg: Option<AudioCfg>,
    pc: Option<Item>,
    app: Option<App>,
    mic: Option<Mic>,
    /// écran filmé (« \\.\DISPLAY1 ») : le jeu suivi est celui en plein écran dessus
    screen: String,
    meters: Meters,
    gout: GameOut,
}

/// En « son du PC » : la sortie où joue le jeu en plein écran, écoutée en plus quand ce n'est pas celle
/// par défaut (sinon son son manquerait).
#[derive(Default)]
struct GameOut {
    item: Option<Item>,
    /// sortie écoutée en plus (vide : aucune)
    dev: String,
    /// jeu regardé (0 : aucun)
    pid: u32,
    checked: Option<Instant>,
}

fn err<E: std::fmt::Debug>(what: &'static str) -> impl Fn(E) -> String {
    move |e| format!("{what}: {e:?}")
}

impl Audio {
    pub fn new(scene: ObsSceneRef, tracks: bool, screen: String) -> Audio {
        Audio { scene, tracks, cfg: None, pc: None, app: None, mic: None, screen, meters: Meters::new(), gout: GameOut::default() }
    }

    /// Crée une source de son et la pose dans la scène (mélangée dans la piste 1, et dans `track` si les
    /// pistes sont séparées).
    fn add(&mut self, id: &str, name: &str, settings: ObsData, track: u32) -> Result<Item, String> {
        let src = ObsSourceRef::new(id, name, Some(settings.into_immutable()), None, self.scene.runtime().clone()).map_err(err("source"))?;
        let mask = if self.tracks { 1 | (1 << track) } else { 1 };
        src.set_audio_mixes(AudioMixMask::from_bits(mask).map_err(err("mixes"))?).map_err(err("mixes"))?;
        self.scene.add(src).map_err(err("scene"))
    }

    fn data(&self) -> Result<ObsData, String> {
        ObsData::new(self.scene.runtime().clone()).map_err(err("data"))
    }

    fn remove(&mut self, item: &Item) {
        let _ = self.scene.remove_item(item);
    }

    /// Le filtre anti-bruit d'OBS (RNNoise) posé sur le micro, s'il est installé.
    fn noise_filter(&self, mic: &Item) -> Option<ObsFilterRef> {
        if !crate::obsrt::has_noise_filter() {
            log("video: noise filter not installed yet");
            return None;
        }
        let mut f = self.data().ok()?;
        f.set_string("method", "rnnoise").ok()?;
        let fl = ObsFilterRef::new("noise_suppress_filter_v2", "noise", Some(f.into_immutable()), None, self.scene.runtime().clone())
            .map_err(|e| log(&format!("video: noise filter: {e:?}")))
            .ok()?;
        mic.inner_source().apply_filter(&fl).map_err(|e| log(&format!("video: noise filter: {e:?}"))).ok()?;
        Some(fl)
    }

    /// Met le son au niveau des réglages : ajoute, enlève ou règle chaque source.
    pub fn apply(&mut self, new: &AudioCfg) {
        if self.cfg.as_ref() == Some(new) {
            return;
        }
        if let Err(e) = self.apply_inner(new) {
            log(&format!("video: sound: {e}"));
        }
        self.cfg = Some(new.clone());
    }

    fn apply_inner(&mut self, new: &AudioCfg) -> Result<(), String> {
        // son du PC (toujours là quand il est activé : il prend le relais tant qu'aucun jeu n'est suivi)
        if new.pc && self.pc.is_none() {
            let mut s = self.data()?;
            s.set_string("device_id", "default").map_err(err("settings"))?;
            match self.add("wasapi_output_capture", "pc sound", s, 1) {
                Ok(item) => {
                    self.pc = Some(item);
                    // la sortie par défaut de Windows : c'est elle qu'on écoute
                    let out = crate::audiodev::default_output().map(|d| d.1).unwrap_or_else(|| "?".into());
                    log(&format!("video: PC sound on ({out})"));
                }
                Err(e) => log(&format!("video: PC sound unavailable ({e})")),
            }
        } else if !new.pc {
            if let Some(i) = self.pc.take() {
                self.remove(&i);
                log("video: PC sound off");
            }
        }
        // seulement le jeu : une source qui écoute un seul programme, choisi au fil des tours
        let want_app = new.pc && new.game_only;
        if want_app && self.app.is_none() {
            let mut s = self.data()?;
            s.set_string("window", "").map_err(err("settings"))?;
            s.set_int("priority", 2).map_err(err("settings"))?; // le programme compte, pas le titre de la fenêtre
            // pas disponible avant Windows 10 2004 : le son de tout le PC reste, et le reste se règle quand même
            match self.add("wasapi_process_output_capture", "game sound", s, 1) {
                Ok(item) => self.app = Some(App { item, target: None }),
                Err(e) => log(&format!("video: game sound unavailable ({e}), PC sound instead")),
            }
        } else if !want_app {
            if let Some(a) = self.app.take() {
                self.remove(&a.item);
            }
            // plus de jeu suivi : le son de tout le PC reprend
            if let Some(i) = &self.pc {
                let _ = i.inner_source().set_muted(false);
            }
        }
        // micro : refait s'il change d'appareil ou de filtre
        let redo = self.mic.as_ref().is_some_and(|m| !new.mic || m.dev != new.mic_dev || m.noise != new.noise);
        if redo {
            if let Some(m) = self.mic.take() {
                self.remove(&m.item);
                log("video: microphone off");
            }
        }
        if new.mic && self.mic.is_none() {
            crate::audiodev::no_ducking(&new.mic_dev);
            let mut s = self.data()?;
            s.set_string("device_id", new.mic_dev.as_str()).map_err(err("settings"))?;
            match self.add("wasapi_input_capture", "microphone", s, 2) {
                Ok(item) => {
                    let filter = if new.noise { self.noise_filter(&item) } else { None };
                    log(&format!("video: microphone on ({}{})", new.mic_dev, if filter.is_some() { ", noise reduction" } else { "" }));
                    self.mic = Some(Mic { item, dev: new.mic_dev.clone(), noise: new.noise, _filter: filter });
                }
                Err(e) => log(&format!("video: microphone unavailable ({e})")),
            }
        }
        // volumes (100 % = tel quel)
        let vol = |v: u32| LinearVolume::new(v as f32 / 100.0).unwrap_or(LinearVolume::silence());
        if let Some(i) = &self.pc {
            let _ = i.inner_source().set_volume(vol(new.pc_vol));
        }
        if let Some(a) = &self.app {
            let _ = a.item.inner_source().set_volume(vol(new.pc_vol));
        }
        if let Some(m) = &self.mic {
            let _ = m.item.inner_source().set_volume(vol(new.mic_vol));
        }
        if let Some(i) = &self.gout.item {
            let _ = i.inner_source().set_volume(vol(new.pc_vol));
        }
        self.cfg = Some(new.clone());
        self.follow_game(true);
        self.follow_output(true);
        self.rewatch();
        Ok(())
    }

    /// Les niveaux repartent de zéro avec les sources actuelles.
    fn rewatch(&mut self) {
        let list = [
            ("PC sound", self.pc.as_ref()),
            ("game output", self.gout.item.as_ref()),
            ("game sound", self.app.as_ref().map(|a| &a.item)),
            ("microphone", self.mic.as_ref().map(|m| &m.item)),
        ];
        let mixes = if self.tracks { 3 } else { 1 };
        self.meters.watch(&list, mixes, self.scene.runtime());
    }

    /// En « son du PC » (toutes les 2 s) : si le jeu en plein écran joue sur une autre sortie que celle
    /// par défaut, elle est écoutée en plus ; plus de jeu, plus d'écoute en plus.
    fn follow_output(&mut self, force: bool) {
        let Some(cfg) = self.cfg.as_ref() else { return };
        if !force && self.gout.checked.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) {
            return;
        }
        self.gout.checked = Some(Instant::now());
        // « seulement le jeu » écoute déjà le programme lui-même, où qu'il joue
        let watch = cfg.pc && self.app.is_none();
        let pc_vol = cfg.pc_vol;
        let mut want = String::new();
        // un nouveau jeu : les niveaux repartent pour être écrits pendant qu'il joue
        let mut fresh_game = false;
        let game = if watch { crate::video::fullscreen_window(&self.screen).and_then(window_spec) } else { None };
        match game {
            Some((pid, exe, _)) => {
                let outs = crate::audiodev::outputs_of(pid);
                if !outs.is_empty() {
                    let (def_id, def_name) = crate::audiodev::default_output().unwrap_or_default();
                    let fresh = self.gout.pid != pid;
                    fresh_game = fresh;
                    if outs.iter().any(|o| o.0 == def_id) {
                        if fresh {
                            log(&format!("video: {exe} plays on the default output ({def_name})"));
                        }
                    } else {
                        let o = outs.iter().find(|o| o.2).unwrap_or(&outs[0]);
                        want = o.0.clone();
                        if fresh || self.gout.dev != want {
                            log(&format!("video: {exe} plays on {} (default output: {def_name}), listened to as well", o.1));
                        }
                    }
                    self.gout.pid = pid;
                }
            }
            None => self.gout.pid = 0,
        }
        if want == self.gout.dev {
            if fresh_game && !force {
                self.rewatch();
            }
            return;
        }
        if let Some(i) = self.gout.item.take() {
            self.remove(&i);
        }
        if !want.is_empty() {
            let added = self.data().and_then(|mut s| {
                s.set_string("device_id", want.as_str()).map_err(err("settings"))?;
                self.add("wasapi_output_capture", "game output", s, 1)
            });
            match added {
                Ok(item) => {
                    let _ = item.inner_source().set_volume(LinearVolume::new(pc_vol as f32 / 100.0).unwrap_or(LinearVolume::silence()));
                    self.gout.item = Some(item);
                }
                Err(e) => log(&format!("video: game output unavailable ({e})")),
            }
        }
        self.gout.dev = want;
        self.rewatch();
    }

    /// À chaque tour : en « seulement le jeu », suit le programme en plein écran sur l'écran filmé. Tant
    /// qu'aucun jeu n'est suivi (ou après sa fermeture), le son de tout le PC prend le relais.
    pub fn tick(&mut self) {
        self.follow_game(false);
        self.follow_output(false);
        self.meters.tick();
    }

    fn follow_game(&mut self, force: bool) {
        let Some(app) = self.app.as_mut() else { return };
        let mut changed = force;
        // le jeu suivi s'est fermé : plus de cible
        if let Some((exe, hwnd)) = &app.target {
            if !window_alive(*hwnd) {
                log(&format!("video: {exe} closed, PC sound again"));
                app.target = None;
                changed = true;
            }
        }
        // un programme en plein écran au premier plan : c'est lui qu'on écoute
        if let Some(hwnd) = crate::video::fullscreen_window(&self.screen) {
            if app.target.as_ref().map(|t| t.1) != Some(hwnd) {
                if let Some((_, exe, spec)) = window_spec(hwnd) {
                    if app.target.as_ref().map(|t| t.0.as_str()) != Some(exe.as_str()) {
                        let mut s = match ObsData::new(self.scene.runtime().clone()) {
                            Ok(s) => s,
                            Err(_) => return,
                        };
                        let ok = s.set_string("window", spec.as_str()).is_ok() && s.set_int("priority", 2).is_ok() && app.item.inner_source().update_settings(s).is_ok();
                        if ok {
                            log(&format!("video: game sound from {exe}"));
                        }
                    }
                    app.target = Some((exe, hwnd));
                    changed = true;
                }
            }
        }
        if changed {
            // le son de tout le PC se tait pendant qu'un jeu est suivi (sinon il serait en double)
            let following = app.target.is_some();
            if let Some(i) = &self.pc {
                let _ = i.inner_source().set_muted(following);
            }
            let _ = app.item.inner_source().set_muted(!following);
        }
    }
}

/// Niveaux du son, pour le journal : ce que chaque source capte et ce que contient la piste 1 (celle que
/// les lecteurs jouent). Écrits 15 s puis 1 min après la mise en route ou un changement de réglages :
/// une source qui ne capte que du silence, ou un mélange où elle manque, se voit tout de suite.
struct Meters {
    list: Vec<(&'static str, ObsVolumeMeter, SignalReceiver<VolumeMeterFrame>, f32)>,
    /// pistes du fichier (1, ou 3 avec les pistes séparées)
    mixes: usize,
    since: Instant,
    /// rapports déjà écrits depuis `since`
    done: usize,
}

/// Secondes après lesquelles les niveaux sont écrits.
const REPORTS: [u64; 2] = [15, 60];

/// Crête de chaque piste (1 à 3) depuis le dernier rapport (bits d'un f32 positif : l'ordre des entiers
/// est le même que celui des nombres), remplie par OBS dans son fil du son.
static MIX_PEAK: [AtomicU32; 3] = [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)];
/// pistes déjà écoutées (une par bit)
static MIX_HOOKED: AtomicU32 = AtomicU32::new(0);

unsafe extern "C" fn mix_peak(_param: *mut std::ffi::c_void, mix: usize, data: *mut libobs_wrapper::sys::audio_data) {
    let Some(d) = data.as_ref() else { return };
    let Some(slot) = MIX_PEAK.get(mix) else { return };
    let mut m = 0f32;
    // le mélange est en flottants, un plan par canal (stéréo)
    for &plane in d.data.iter().take(2) {
        if plane.is_null() {
            continue;
        }
        for s in std::slice::from_raw_parts(plane as *const f32, d.frames as usize) {
            m = m.max(s.abs());
        }
    }
    if m.is_finite() {
        slot.fetch_max(m.to_bits(), Ordering::Relaxed);
    }
}

fn db_label(db: f32) -> String {
    if db.is_finite() && db > -90.0 {
        format!("{db:.0} dB")
    } else {
        "silence".into()
    }
}

impl Meters {
    fn new() -> Meters {
        Meters { list: Vec::new(), mixes: 1, since: Instant::now(), done: REPORTS.len() }
    }

    /// Repart de zéro avec les sources actuelles.
    fn watch(&mut self, sources: &[(&'static str, Option<&Item>)], mixes: usize, rt: &libobs_wrapper::runtime::ObsRuntime) {
        self.list.clear();
        for &(name, item) in sources {
            let Some(item) = item else { continue };
            match item.inner_source().create_volume_meter(ObsFaderScale::Cubic, ObsPeakMeterType::SamplePeak) {
                Ok(m) => {
                    let rx = m.on_update();
                    self.list.push((name, m, rx, f32::NEG_INFINITY));
                }
                Err(e) => log(&format!("video: {name} meter: {e:?}")),
            }
        }
        self.mixes = mixes.clamp(1, MIX_PEAK.len());
        for mix in 0..self.mixes {
            let bit = 1u32 << mix;
            if MIX_HOOKED.fetch_or(bit, Ordering::Relaxed) & bit == 0 {
                let hooked = rt.run_with_obs_result(move || unsafe {
                    libobs_wrapper::sys::obs_add_raw_audio_callback(mix, std::ptr::null(), Some(mix_peak), std::ptr::null_mut());
                });
                if hooked.is_err() {
                    MIX_HOOKED.fetch_and(!bit, Ordering::Relaxed);
                }
            }
        }
        for p in &MIX_PEAK {
            p.store(0, Ordering::Relaxed);
        }
        self.since = Instant::now();
        self.done = 0;
    }

    fn tick(&mut self) {
        if self.done >= REPORTS.len() {
            return;
        }
        // crête de chaque source, avant son volume (ce qu'elle capte vraiment)
        for (_, _, rx, peak) in self.list.iter_mut() {
            while let Ok(f) = rx.try_recv() {
                for v in f.input_peak.iter().take(2) {
                    if *v > *peak {
                        *peak = *v;
                    }
                }
            }
        }
        let secs = self.since.elapsed().as_secs();
        if secs < REPORTS[self.done] {
            return;
        }
        let from = if self.done == 0 { 0 } else { REPORTS[self.done - 1] };
        let mut parts: Vec<String> = self.list.iter().map(|(n, _, _, p)| format!("{n} {}", db_label(*p))).collect();
        let hooked = MIX_HOOKED.load(Ordering::Relaxed);
        for (mix, peak) in MIX_PEAK.iter().enumerate().take(self.mixes) {
            if hooked & (1 << mix) != 0 {
                let v = f32::from_bits(peak.swap(0, Ordering::Relaxed));
                parts.push(format!("track {} {}", mix + 1, db_label(20.0 * v.max(1e-9).log10())));
            }
        }
        log(&format!("video: sound levels {from}-{secs} s: {}", parts.join(", ")));
        for (_, _, _, p) in self.list.iter_mut() {
            *p = f32::NEG_INFINITY;
        }
        self.done += 1;
    }
}

fn window_alive(hwnd: isize) -> bool {
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(hwnd as _) != 0 }
}

/// Programme d'une fenêtre (identifiant, nom), et la façon dont OBS la désigne (« titre:classe:programme »,
/// avec « # » et « : » codés).
pub(crate) fn window_spec(hwnd: isize) -> Option<(u32, String, String)> {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION},
        UI::WindowsAndMessaging::{GetClassNameW, GetWindowTextW, GetWindowThreadProcessId},
    };
    unsafe {
        let w = hwnd as _;
        let mut pid = 0u32;
        GetWindowThreadProcessId(w, &mut pid);
        if pid == 0 || pid == std::process::id() {
            return None;
        }
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0;
        CloseHandle(h);
        if !ok {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let exe = path.rsplit(['\\', '/']).next().unwrap_or(&path).to_string();
        // Windows lui-même (Alt+Tab, menu Démarrer, recherche, son outil de capture…) et Shirokap ne sont
        // pas des jeux
        let low = exe.to_lowercase();
        if low.starts_with("shirokap")
            || ["explorer.exe", "shellexperiencehost.exe", "startmenuexperiencehost.exe", "searchhost.exe", "searchapp.exe", "lockapp.exe", "textinputhost.exe", "applicationframehost.exe", "snippingtool.exe", "screenclippinghost.exe"].contains(&low.as_str())
        {
            return None;
        }
        let mut t = [0u16; 512];
        let n = GetWindowTextW(w, t.as_mut_ptr(), t.len() as i32).max(0) as usize;
        let title = String::from_utf16_lossy(&t[..n]);
        let mut c = [0u16; 256];
        let n = GetClassNameW(w, c.as_mut_ptr(), c.len() as i32).max(0) as usize;
        let class = String::from_utf16_lossy(&c[..n]);
        let enc = |s: &str| s.replace('#', "#22").replace(':', "#3A");
        Some((pid, exe.clone(), format!("{}:{}:{}", enc(&title), enc(&class), enc(&exe))))
    }
}

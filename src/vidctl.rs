//! Côté tray : lance l'enregistreur vidéo (processus à part, voir video.rs) quand il sert, lui passe
//! les commandes (clip, enregistrement) et suit ce qu'il fait. Sans replay ni enregistrement en cours,
//! il n'y a pas d'enregistreur : OBS n'occupe alors aucune mémoire.

use crate::common::*;
use crate::{obsrt, vidcfg};
use std::{
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant, SystemTime},
};

/// Ce que l'enregistreur annonce.
pub enum Event {
    /// prêt (famille de l'encodeur utilisé)
    Ready(String),
    /// une autre carte que celle attendue encode : attendue, utilisée (familles d'encodeurs)
    Instead(String, String),
    /// clip gardé : fichier, durée (s), poids, raccourci parce que la mémoire du replay était pleine
    Clip(PathBuf, u64, u64, bool),
    /// l'enregistrement a commencé
    Recording,
    /// enregistrement terminé : fichier, durée (s), poids
    Saved(PathBuf, u64, u64),
    /// enregistrement arrêté (et gardé) parce que le disque est presque plein
    Full,
    /// échec : « start », « clip », « rec » ou « crash » (le détail est dans le journal)
    Error(String),
}

enum Line {
    Ev(Event),
    Exited,
}

struct Proc {
    child: Child,
    stdin: Option<ChildStdin>,
    rx: mpsc::Receiver<Line>,
    /// lancé avec le replay
    buffer: bool,
    ready: bool,
    /// ce qui encode, et la carte attendue quand ce n'est pas elle (familles d'encodeurs)
    used: String,
    instead: String,
    /// réglages avec lesquels il a été lancé
    sig: String,
    /// « quit » déjà envoyé : il s'arrête
    quitting: bool,
    /// il a annoncé qu'il ne pouvait pas démarrer
    start_failed: bool,
}

#[derive(Default)]
pub struct VideoCtl {
    proc: Option<Proc>,
    /// enregistrement demandé ou en cours (début)
    rec_since: Option<SystemTime>,
    rec_asked: bool,
    /// échecs de démarrage d'affilée (réessai de plus en plus tard, abandon au 3e)
    fails: u32,
    retry_at: Option<Instant>,
    failed_sig: String,
    /// compte à rebours avant un enregistrement : quand il finit
    go_at: Option<Instant>,
    /// « Réessayer » : à relancer, dès qu'aucun enregistrement n'est en cours
    again: bool,
}

/// Le replay doit-il tourner ?
fn want_buffer(cfg: &Config) -> bool {
    cfg.video && cfg.video_buffer && obsrt::installed()
}

impl VideoCtl {
    pub fn recording(&self) -> bool {
        self.rec_since.is_some() || self.rec_asked
    }

    pub fn rec_since(&self) -> Option<SystemTime> {
        self.rec_since
    }

    /// Le replay garde-t-il les dernières secondes en ce moment ?
    pub fn buffer_on(&self) -> bool {
        self.proc.as_ref().is_some_and(|p| p.buffer && p.ready && !p.quitting)
    }

    /// Le replay est-il en train de démarrer (OBS se charge) ?
    pub fn buffer_starting(&self) -> bool {
        self.proc.as_ref().is_some_and(|p| p.buffer && !p.ready && !p.quitting)
    }

    /// Relance l'enregistreur (une autre carte graphique encode à la place de celle attendue).
    pub fn retry(&mut self) {
        self.again = true;
        self.fails = 0;
    }

    /// Ce que fait l'enregistreur en ce moment, pour le menu et les réglages.
    pub fn state(&self) -> vidcfg::State {
        let p = self.proc.as_ref().filter(|p| p.ready && !p.quitting);
        let card = |f: Option<&String>| vidcfg::known(f.map(|s| s.as_str()));
        vidcfg::State { buffer: self.buffer_on(), rec_since: self.rec_since(), used: card(p.map(|p| &p.used)), instead: card(p.map(|p| &p.instead)) }
    }

    fn send(&mut self, line: &str) -> bool {
        let Some(p) = self.proc.as_mut() else { return false };
        let ok = p.stdin.as_mut().is_some_and(|s| writeln!(s, "{line}").and_then(|_| s.flush()).is_ok());
        if !ok {
            log(&format!("video: could not reach the recorder ({line})"));
        }
        ok
    }

    fn spawn(&mut self, cfg: &Config, buffer: bool) -> bool {
        let exe = match obsrt::ensure_recorder() {
            Ok(e) => e,
            Err(e) => {
                log(&format!("video: {e}"));
                obsrt::recorder_exe()
            }
        };
        let mut cmd = Command::new(&exe);
        cmd.arg("--recorder");
        if buffer {
            cmd.arg("buffer");
        }
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let spawned = cmd.current_dir(obsrt::runtime_dir()).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
        let mut child = match spawned {
            Ok(c) => c,
            Err(e) => {
                log(&format!("video: could not start the recorder: {e}"));
                return false;
            }
        };
        let stdin = child.stdin.take();
        let stdout = child.stdout.take();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            if let Some(out) = stdout {
                for line in BufReader::new(out).lines() {
                    let Ok(l) = line else { break };
                    if let Some(ev) = parse(&l) {
                        if tx.send(Line::Ev(ev)).is_err() {
                            return;
                        }
                    }
                }
            }
            let _ = tx.send(Line::Exited);
        });
        log(&format!("video: recorder started (replay {})", if buffer { "on" } else { "off" }));
        self.proc = Some(Proc { child, stdin, rx, buffer, ready: false, used: String::new(), instead: String::new(), sig: vidcfg::signature(cfg), quitting: false, start_failed: false });
        true
    }

    /// Garde le replay dans un clip. Faux si le replay ne tourne pas.
    pub fn clip(&mut self, title: &str, app: &str) -> bool {
        self.buffer_on() && self.send(&format!("clip\t{}\t{}", one_line(title), one_line(app)))
    }

    /// L'enregistreur tourne ou démarre : il peut recevoir « rec ».
    fn ensure(&mut self, cfg: &Config) -> bool {
        if !cfg.video || !obsrt::installed() {
            return false;
        }
        if self.proc.as_ref().is_none_or(|p| p.quitting) {
            if let Some(mut p) = self.proc.take() {
                let _ = p.child.wait(); // l'ancien finit de s'arrêter
            }
            return self.spawn(cfg, want_buffer(cfg));
        }
        true
    }

    /// Lance le compte à rebours ; l'enregistreur démarre pendant ce temps, s'il ne tournait pas.
    pub fn count_down(&mut self, cfg: &Config, wait: Duration) -> bool {
        let ok = self.ensure(cfg);
        self.go_at = ok.then(|| Instant::now() + wait);
        ok
    }

    pub fn counting(&self) -> bool {
        self.go_at.is_some()
    }

    pub fn cancel_count(&mut self) {
        self.go_at = None;
    }

    /// Le compte à rebours vient de finir (vrai une seule fois).
    pub fn count_over(&mut self) -> bool {
        self.go_at.take_if(|t| Instant::now() >= *t).is_some()
    }

    /// Démarre ou arrête l'enregistrement.
    pub fn toggle_rec(&mut self, cfg: &Config, title: &str, app: &str) {
        if self.recording() {
            self.send("stop");
            return;
        }
        if self.ensure(cfg) && self.send(&format!("rec\t{}\t{}", one_line(title), one_line(app))) {
            self.rec_asked = true;
        }
    }

    /// À chaque tour du tray : lit ce que l'enregistreur a annoncé, le lance ou l'arrête selon les
    /// réglages. Renvoie les événements à montrer.
    pub fn tick(&mut self, cfg: &Config) -> Vec<Event> {
        let mut out = Vec::new();
        let mut exited = false;
        if let Some(p) = self.proc.as_mut() {
            while let Ok(l) = p.rx.try_recv() {
                match l {
                    Line::Exited => exited = true,
                    Line::Ev(ev) => {
                        match &ev {
                            Event::Ready(used) => {
                                p.ready = true;
                                p.used = used.clone();
                                self.fails = 0;
                            }
                            Event::Instead(wanted, _) => p.instead = wanted.clone(),
                            Event::Recording => {
                                self.rec_asked = false;
                                self.rec_since = Some(SystemTime::now());
                            }
                            Event::Saved(..) => {
                                self.rec_since = None;
                                self.rec_asked = false;
                            }
                            Event::Error(what) if what == "rec" || what == "short" => {
                                self.rec_since = None;
                                self.rec_asked = false;
                            }
                            Event::Error(what) if what == "start" => p.start_failed = true,
                            _ => {}
                        }
                        out.push(ev);
                    }
                }
            }
        }
        if exited {
            self.go_at = None;
            if let Some(mut p) = self.proc.take() {
                let code = p.child.wait().ok().and_then(|s| s.code());
                if !p.quitting {
                    // arrêt imprévu : réessai de plus en plus tard, abandon au 3e échec (jusqu'à un
                    // changement de réglages)
                    if p.ready {
                        log("video: the recorder stopped unexpectedly");
                        out.push(Event::Error("crash".into()));
                    } else if !p.start_failed {
                        log(&format!("video: the recorder could not start (exit code {code:?})"));
                        out.push(Event::Error("start".into()));
                    }
                    self.fails += 1;
                    self.failed_sig = p.sig.clone();
                    self.retry_at = Some(Instant::now() + Duration::from_secs(15 * self.fails as u64));
                }
            }
            if self.recording() {
                self.rec_since = None;
                self.rec_asked = false;
            }
        }
        let sig = vidcfg::signature(cfg);
        if sig != self.failed_sig {
            self.fails = 0; // réglages changés : on retente
        }
        let want = want_buffer(cfg);
        let busy = self.recording() || self.counting();
        if let Some(p) = self.proc.as_mut() {
            // plus utile (replay coupé, enregistrement fini), ou réglages changés : il s'arrête (pas
            // pendant un enregistrement, sauf si la vidéo est coupée)
            let stale = (p.buffer != want || p.sig != sig || !p.buffer || self.again) && !busy;
            if !p.quitting && (stale || !cfg.video || !obsrt::installed()) {
                p.quitting = true;
                self.again = false;
                if let Some(s) = p.stdin.as_mut() {
                    let _ = writeln!(s, "quit");
                    let _ = s.flush();
                }
                p.stdin = None; // fin de l'entrée : il s'arrête même s'il n'a pas lu « quit »
            }
        } else if want && self.fails < 3 && self.retry_at.is_none_or(|t| Instant::now() >= t) {
            self.retry_at = None;
            self.again = false;
            self.spawn(cfg, true);
        }
        out
    }

    /// Le tray s'arrête : l'enregistreur termine proprement (l'enregistrement en cours est gardé).
    pub fn shutdown(&mut self) {
        if let Some(mut p) = self.proc.take() {
            p.stdin = None;
            for _ in 0..80 {
                if matches!(p.child.try_wait(), Ok(Some(_))) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            let _ = p.child.kill();
        }
    }
}

/// Titre de fenêtre sur une seule ligne, sans tabulation (séparateur des commandes).
fn one_line(s: &str) -> String {
    s.replace(['\t', '\r', '\n'], " ")
}

fn parse(line: &str) -> Option<Event> {
    let rest = line.strip_prefix("@shk ")?;
    let f: Vec<&str> = rest.split('\t').collect();
    let num = |i: usize| f.get(i).and_then(|s| s.trim().parse::<u64>().ok()).unwrap_or(0);
    Some(match f[0] {
        "ready" => Event::Ready(vidcfg::family(f.get(1).unwrap_or(&"")).to_string()),
        "recording" => Event::Recording,
        "full" => Event::Full,
        "instead" => Event::Instead(f.get(1)?.to_string(), f.get(2)?.to_string()),
        "clip" => Event::Clip(PathBuf::from(f.get(1)?), num(2), num(3), num(4) == 1),
        "rec" => Event::Saved(PathBuf::from(f.get(1)?), num(2), num(3)),
        "error" => Event::Error(f.get(1).unwrap_or(&"").to_string()),
        _ => return None,
    })
}

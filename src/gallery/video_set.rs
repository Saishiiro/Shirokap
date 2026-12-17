// Paramètres > Capture > Vidéo (aperçu technique) : installer le moteur vidéo (OBS) et l'essayer.
use super::*;
use crate::obsrt;
use std::sync::{atomic::Ordering, mpsc::Receiver, Arc};

type Job<T> = Receiver<Result<T, String>>;

#[derive(Default)]
pub(super) struct VideoProto {
    /// installation en cours : son avancement et sa fin
    install: Option<(Arc<obsrt::Progress>, Job<()>)>,
    /// test d'enregistrement en cours : sa fin (encodeur utilisé et poids, ou l'erreur)
    test: Option<(std::time::Instant, Job<(String, u64)>)>,
    /// dernier message : réussi ?, texte
    msg: Option<(bool, String)>,
    /// place prise par le moteur installé (calculée une fois)
    size: Option<u64>,
}

/// Nom lisible de l'encodeur choisi par OBS.
fn encoder_name(id: &str) -> String {
    let id = id.to_ascii_lowercase();
    if id.contains("nvenc") {
        "NVIDIA NVENC".into()
    } else if id.contains("amf") {
        "AMD AMF".into()
    } else if id.contains("qsv") {
        "Intel Quick Sync".into()
    } else if id.contains("x264") {
        tr("processeur (x264)").into()
    } else {
        id
    }
}

/// Lance la copie posée à côté d'OBS et attend la fin de ses 10 secondes.
fn run_test() -> Result<(String, u64), String> {
    let exe = obsrt::ensure_recorder()?;
    let out = obsrt::test_file();
    let _ = std::fs::remove_file(&out);
    let mut child = Command::new(&exe).arg("--video-test").arg(&out).current_dir(obsrt::runtime_dir()).spawn().map_err(|e| e.to_string())?;
    // 10 s d'enregistrement, plus le démarrage et l'arrêt d'OBS : au-delà d'une minute, il est bloqué
    let t0 = std::time::Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        if t0.elapsed() > std::time::Duration::from_secs(60) {
            let _ = child.kill();
            return Err("no answer after 60 s".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    if !status.success() {
        return Err(format!("exit code {:?}", status.code()));
    }
    let encoder = std::fs::read_to_string(log_dir().join("video-test.txt")).unwrap_or_default();
    Ok((encoder.trim().to_string(), std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0)))
}

impl App {
    pub(super) fn set_video_proto(&mut self, ui: &mut egui::Ui) {
        let v = &mut self.video;
        // fin de l'installation
        if let Some((_, rx)) = &v.install {
            if let Ok(r) = rx.try_recv() {
                v.install = None;
                v.size = None;
                v.msg = Some(match r {
                    Ok(()) => (true, tr("Moteur vidéo installé.").to_string()),
                    Err(e) if e == "cancelled" => (false, tr("Installation annulée.").to_string()),
                    Err(e) => (false, trf("L'installation a échoué : {0}", &[&e])),
                });
            } else {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            }
        }
        // fin du test
        if let Some((_, rx)) = &v.test {
            if let Ok(r) = rx.try_recv() {
                v.test = None;
                v.msg = Some(match r {
                    Ok((enc, size)) => {
                        let _ = Command::new("explorer").arg(obsrt::test_file()).spawn(); // la vidéo s'ouvre dans le lecteur par défaut
                        (true, trf("Réussi : {0} enregistrées avec {1}.", &[&human(size), &encoder_name(&enc)]))
                    }
                    Err(e) => {
                        log(&format!("video test: {e}"));
                        (false, tr("Le test a échoué. Le détail est dans le journal (obs.log et shirokap.log).").to_string())
                    }
                });
            } else {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            }
        }
        let installed = obsrt::installed();
        if installed && v.size.is_none() && v.install.is_none() {
            v.size = Some(obsrt::installed_size());
        }
        group(ui, tr("Vidéo (aperçu technique)"), |ui, rows| {
            if let Some((p, _)) = &v.install {
                let desc = if p.cancel.load(Ordering::Acquire) {
                    tr("Annulation…").to_string()
                } else if p.stage.load(Ordering::Acquire) == 0 {
                    let done = p.done.load(Ordering::Acquire);
                    trf("Téléchargement… {0} sur {1}", &[&human(done), &human(obsrt::OBS_SIZE)])
                } else {
                    tr("Vérifié. Installation des fichiers utiles…").to_string()
                };
                row(ui, rows, tr("Moteur vidéo (OBS)"), &desc, |ui| {
                    progress(ui, p.frac());
                    if pill(ui, icons::CLOSE, tr("Annuler")).clicked() {
                        p.cancel.store(true, Ordering::Release);
                    }
                });
            } else if installed {
                let desc = trf("OBS {0} est installé ({1}). Il ne tourne que pendant un enregistrement.", &[&obsrt::OBS_VERSION, &human(v.size.unwrap_or(0))]);
                row(ui, rows, tr("Moteur vidéo (OBS)"), &desc, |ui| {
                    ui.add_enabled_ui(v.test.is_none(), |ui| {
                        if pill(ui, icons::TRASH, tr("Supprimer")).clicked() {
                            v.msg = Some(match obsrt::uninstall() {
                                Ok(()) => (true, tr("Moteur vidéo supprimé.").to_string()),
                                Err(e) => (false, trf("Suppression impossible : {0}", &[&e])),
                            });
                            v.size = None;
                        }
                    });
                    if pill(ui, icons::FOLDER, tr("Dossier")).clicked() {
                        let _ = Command::new("explorer").arg(obsrt::runtime_dir()).spawn();
                    }
                });
            } else {
                let desc = trf(
                    "Pas installé. Téléchargement unique d'environ {0} depuis les versions officielles d'OBS, vérifié par son empreinte ; environ {1} restent sur le disque.",
                    &[&human(obsrt::OBS_SIZE), &human(56_000_000)],
                );
                row(ui, rows, tr("Moteur vidéo (OBS)"), &desc, |ui| {
                    if accent_pill(ui, icons::EXPORT, tr("Installer")).clicked() {
                        let p = Arc::new(obsrt::Progress::default());
                        let (tx, rx) = std::sync::mpsc::channel();
                        let p2 = p.clone();
                        std::thread::spawn(move || {
                            let _ = tx.send(obsrt::install(&p2));
                        });
                        v.install = Some((p, rx));
                        v.msg = None;
                    }
                });
            }
            if installed && v.install.is_none() {
                let desc = match &v.test {
                    Some((t0, _)) => trf("Enregistrement en cours… {0} s", &[&t0.elapsed().as_secs().min(10)]),
                    None => tr("Enregistre 10 secondes de l'écran principal en MP4, puis ouvre la vidéo.").to_string(),
                };
                row(ui, rows, tr("Tester l'enregistrement"), &desc, |ui| {
                    ui.add_enabled_ui(v.test.is_none(), |ui| {
                        if accent_pill(ui, icons::PLAY, tr("Tester")).clicked() {
                            let (tx, rx) = std::sync::mpsc::channel();
                            std::thread::spawn(move || {
                                let _ = tx.send(run_test());
                            });
                            v.test = Some((std::time::Instant::now(), rx));
                            v.msg = None;
                        }
                    });
                });
            }
            if let Some((ok, m)) = &v.msg {
                let icon = if *ok { icons::CHECK } else { icons::ALERT };
                row(ui, rows, &ic(icon, if *ok { tr("Résultat") } else { tr("Problème") }), m, |_| {});
            }
        });
    }
}

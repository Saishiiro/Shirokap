// Paramètres > Vidéo : moteur (OBS), replay, qualité, capture, notification.
use super::*;
use crate::{obsrt, vidcfg};
use std::sync::{atomic::Ordering, mpsc::Receiver, Arc};

type Job<T> = Receiver<Result<T, String>>;

#[derive(Default)]
pub(super) struct VideoProto {
    /// installation en cours : son avancement et sa fin
    install: Option<(Arc<obsrt::Progress>, Job<()>)>,
    /// suppression en cours (elle attend que l'enregistreur s'arrête)
    removing: Option<Job<()>>,
    /// test d'enregistrement en cours : sa fin (encodeur utilisé, ou l'erreur)
    test: Option<(std::time::Instant, Job<String>)>,
    /// dernier message : réussi ?, texte
    msg: Option<(bool, String)>,
    /// message du nettoyage (affiché sous sa ligne)
    clean_msg: Option<String>,
    /// place prise par le moteur installé (calculée une fois)
    size: Option<u64>,
    /// confirmations ouvertes : capture de jeu, suppression du moteur
    ask_game: bool,
    ask_remove: bool,
    ask_logs: bool,
    ask_test: bool,
    /// écrans branchés (nom Windows, nom affiché), relus toutes les quelques secondes
    screens: Option<(std::time::Instant, Vec<(String, String)>)>,
    /// micros branchés (identifiant, nom), relus de même
    mics: Option<(std::time::Instant, Vec<(String, String)>)>,
}

/// Les écrans branchés : nom Windows (« \\.\DISPLAY2 ») et nom à afficher (modèle et définition).
fn list_screens() -> Vec<(String, String)> {
    let all = display_info::DisplayInfo::all().unwrap_or_default();
    all.iter()
        .enumerate()
        .map(|(i, d)| {
            let model = if d.friendly_name.trim().is_empty() { trf("Écran {0}", &[&(i + 1)]) } else { d.friendly_name.trim().to_string() };
            (d.name.clone(), format!("{model} · {}×{}", d.width, d.height))
        })
        .collect()
}

/// Lance la copie posée à côté d'OBS et attend la fin de ses 10 secondes.
fn run_test() -> Result<String, String> {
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
    Ok(encoder.trim().to_string())
}

/// « 720p » ; « Écran » quand la vidéo garde la taille de l'écran.
fn res_label(h: u32) -> String {
    match h {
        0 => tr("Écran").to_string(),
        2160 => "4K".into(),
        h => format!("{h}p"),
    }
}

/// Fond des cases (tuiles des presets) : creusé dans les thèmes sombres, teinte des boutons dans les
/// clairs (un fond creusé y serait blanc sur blanc).
fn well(v: &egui::Visuals) -> Color32 {
    if v.dark_mode {
        v.extreme_bg_color
    } else {
        v.widgets.inactive.weak_bg_fill
    }
}

/// Tuile d'un preset : icône, nom, définition et cadence.
fn preset_tile(ui: &mut egui::Ui, rect: Rect, on: bool, icon: &str, name: &str, spec: &str) -> egui::Response {
    let resp = ui.interact(rect, ui.id().with(("preset", name)), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let v = ui.visuals().clone();
    let acc = accent_of(&v);
    let hk = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), crate::motion::t(anim::HOVER));
    let k = ui.ctx().animate_bool_with_time(resp.id.with("on"), on, crate::motion::t(0.2));
    let p = ui.painter();
    p.rect_filled(rect, 14.0, well(&v).lerp_to_gamma(acc, 0.13 * k));
    let stroke = v.widgets.inactive.bg_stroke.color.lerp_to_gamma(v.widgets.hovered.bg_stroke.color, hk).lerp_to_gamma(acc, k);
    p.rect_stroke(rect, 14.0, Stroke::new(1.0 + 0.5 * k, stroke));
    let inner = rect.shrink2(vec2(14.0, 12.0));
    // pastille de l'icône : couleur d'accent quand le preset est choisi
    let tile = Rect::from_min_size(inner.min, vec2(28.0, 28.0));
    let tile_bg = if v.dark_mode { v.widgets.inactive.weak_bg_fill } else { v.extreme_bg_color };
    p.rect_filled(tile, 8.0, tile_bg.lerp_to_gamma(acc, k));
    p.text(tile.center(), Align2::CENTER_CENTER, icon, FontId::proportional(14.0), v.text_color().lerp_to_gamma(on_accent(acc), k));
    if k > 0.01 {
        // coche en haut à droite
        let c = pos2(inner.max.x - 8.0, inner.min.y + 8.0);
        p.circle_filled(c, 9.0, acc.gamma_multiply(k));
        p.text(c, Align2::CENTER_CENTER, icons::CHECK, FontId::proportional(11.0), on_accent(acc).gamma_multiply(k));
    }
    let bold = FontId::new(14.5, egui::FontFamily::Name("bold".into()));
    let y = tile.max.y + 10.0;
    p.text(pos2(inner.min.x, y), Align2::LEFT_TOP, name, bold, v.text_color());
    p.text(pos2(inner.min.x, y + 21.0), Align2::LEFT_TOP, spec, FontId::proportional(12.5), v.weak_text_color());
    resp
}

impl App {
    /// Volume du lecteur vidéo : 0 (muet) à 1 (tel quel).
    pub(super) fn player_volume(&self) -> f32 {
        if self.cfg.player_muted {
            0.0
        } else {
            self.cfg.player_volume.min(100) as f32 / 100.0
        }
    }

    /// Change un réglage tout de suite (sans passer par « Enregistrer ») : sur le disque et ici.
    pub(super) fn save_now(&mut self, f: impl Fn(&mut Config)) {
        let mut disk = Config::load();
        f(&mut disk);
        disk.save();
        f(&mut self.cfg);
        self.saved = toml::to_string(&disk).unwrap_or_default();
        self.cfg_mtime = config_mtime();
    }

    /// Fin des tâches en arrière-plan (installation, suppression, test).
    fn video_jobs(&mut self, ctx: &egui::Context) {
        let mut done_install = None;
        if let Some((_, rx)) = &self.video.install {
            match rx.try_recv() {
                Ok(r) => done_install = Some(r),
                Err(_) => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
            }
        }
        if let Some(r) = done_install {
            let v = &mut self.video;
            v.install = None;
            v.size = None;
            v.msg = match r {
                Ok(()) => None,
                Err(e) if e == "cancelled" => Some((false, tr("Installation annulée.").to_string())),
                Err(e) => Some((false, trf("L'installation a échoué : {0}", &[&e]))),
            };
            if obsrt::installed() {
                // installé : la vidéo s'active tout de suite (le replay démarre avec les réglages par défaut)
                self.save_now(|c| c.video = true);
                self.status = ic(icons::SUCCESS, tr("Vidéo activée"));
            }
        }
        let mut done_remove = None;
        if let Some(rx) = &self.video.removing {
            match rx.try_recv() {
                Ok(r) => done_remove = Some(r),
                Err(_) => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
            }
        }
        if let Some(r) = done_remove {
            let v = &mut self.video;
            v.removing = None;
            v.size = None;
            v.msg = Some(match r {
                Ok(()) => (true, tr("Moteur vidéo supprimé.").to_string()),
                Err(e) => (false, trf("Suppression impossible : {0}", &[&e])),
            });
        }
        let mut done_test = None;
        if let Some((_, rx)) = &self.video.test {
            match rx.try_recv() {
                Ok(r) => done_test = Some(r),
                Err(_) => ctx.request_repaint_after(std::time::Duration::from_millis(250)),
            }
        }
        if let Some(r) = done_test {
            let v = &mut self.video;
            v.test = None;
            v.msg = Some(match r {
                Ok(enc) => {
                    let _ = Command::new("explorer").arg(obsrt::test_file()).spawn(); // la vidéo s'ouvre dans le lecteur par défaut
                    let fam = vidcfg::family(&enc);
                    let name = if fam == "x264" { "CPU (x264)".to_string() } else { vidcfg::family_name(fam).to_string() };
                    (true, trf("Réussi : 10 secondes enregistrées avec {0}.", &[&name]))
                }
                Err(e) => {
                    log(&format!("video test: {e}"));
                    (false, tr("Le test a échoué. Les détails sont dans le journal (obs.log et shirokap.log).").to_string())
                }
            });
        }
    }

    pub(super) fn set_video(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.video_jobs(&ctx);
        page_head(ui, icons::VIDEO, tr("Vidéo"), tr("Des clips des dernières secondes et des enregistrements de l'écran, avec le moteur d'OBS Studio."));
        if !obsrt::installed() || self.video.install.is_some() {
            self.video_engine_card(ui);
            self.reset_row(ui, SetCat::Video);
            return;
        }
        self.video_engine_group(ui);
        ui.add_enabled_ui(self.cfg.video, |ui| {
            self.video_replay(ui);
            self.video_quality(ui);
            self.video_capture(ui);
            self.video_sound(ui);
            self.video_rec(ui);
            self.video_after(ui);
            self.video_troubleshoot(ui);
        });
        self.video_dialogs(&ctx);
        self.reset_row(ui, SetCat::Video);
    }

    /// Moteur pas encore installé : une carte qui explique, et le bouton pour l'installer.
    fn video_engine_card(&mut self, ui: &mut egui::Ui) {
        let v = ui.visuals().clone();
        let acc = accent_of(&v);
        let warn_c = warn(ui);
        egui::Frame::none().fill(v.faint_bg_color).rounding(18.0).inner_margin(egui::Margin::same(22.0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(52.0, 52.0), Sense::hover());
                ui.painter().rect_filled(r, 14.0, cat_tint(SetCat::Video as usize));
                ui.painter().text(r.center(), Align2::CENTER_CENTER, icons::VIDEO, FontId::proportional(24.0), Color32::WHITE);
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.add_space(4.0);
                    ui.label(bold_text(tr("Active la vidéo"), 18.0));
                    ui.label(egui::RichText::new(tr("Garde un clip des dernières secondes avec un simple raccourci, ou enregistre ton écran.")).color(v.weak_text_color()));
                });
            });
            ui.add_space(14.0);
            for (icon, text) in [
                (icons::EXPORT, trf("Le moteur d'OBS Studio (logiciel libre) se télécharge une seule fois depuis ses versions officielles : environ {0}, vérifié grâce à son empreinte.", &[&human(obsrt::OBS_SIZE)])),
                (icons::FOLDER, trf("Une fois installé, il prend environ {0} sur le disque. Tu peux le supprimer à tout moment.", &[&human(56_000_000)])),
                (icons::MEMORY, tr("Il ne tourne que pendant le replay ou un enregistrement : le reste du temps, Shirokap reste aussi léger qu'avant.").to_string()),
            ]
            .into_iter()
            // le micro est activé au départ : on le dit avant d'activer la vidéo
            .chain(self.cfg.video_mic.then(|| (icons::MIC, tr("Le son du PC et le micro sont enregistrés avec l'image. Tu peux couper le micro quand tu veux, dans les réglages de la vidéo ou les réglages rapides.").to_string())))
            {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(icon).size(15.0).color(acc));
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(egui::RichText::new(text).size(13.5)).wrap());
                });
                ui.add_space(4.0);
            }
            ui.add_space(10.0);
            if let Some((p, _)) = &self.video.install {
                let desc = if p.cancel.load(Ordering::Acquire) {
                    tr("Annulation…").to_string()
                } else if p.stage.load(Ordering::Acquire) == 0 {
                    trf("Téléchargement… {0} sur {1}", &[&human(p.done.load(Ordering::Acquire)), &human(obsrt::OBS_SIZE)])
                } else {
                    tr("Vérifié. Installation des fichiers nécessaires…").to_string()
                };
                ui.horizontal(|ui| {
                    progress(ui, p.frac());
                    if pill(ui, icons::CLOSE, tr("Annuler")).clicked() {
                        p.cancel.store(true, Ordering::Release);
                    }
                });
                ui.label(egui::RichText::new(desc).size(13.0).color(v.weak_text_color()));
            } else if accent_pill(ui, icons::EXPORT, tr("Télécharger et activer")).clicked() {
                let p = Arc::new(obsrt::Progress::default());
                let (tx, rx) = std::sync::mpsc::channel();
                let p2 = p.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(obsrt::install(&p2));
                });
                self.video.install = Some((p, rx));
                self.video.msg = None;
            }
            if let Some((ok, m)) = &self.video.msg {
                ui.add_space(6.0);
                let color = if *ok { v.weak_text_color() } else { warn_c };
                ui.label(egui::RichText::new(ic(if *ok { icons::CHECK } else { icons::ALERT }, m)).size(13.0).color(color));
            }
        });
        ui.add_space(18.0);
    }

    /// Moteur installé : activation, état en cours, test, dossier, suppression.
    fn video_engine_group(&mut self, ui: &mut egui::Ui) {
        // moteur installé par une version précédente : les fichiers ajoutés depuis (filtre anti-bruit,
        // licence d'OBS), une fois par session, en arrière-plan
        static COMPLETE: std::sync::Once = std::sync::Once::new();
        if obsrt::installed() {
            COMPLETE.call_once(|| {
                std::thread::spawn(obsrt::complete);
            });
        }
        if self.video.size.is_none() {
            self.video.size = Some(obsrt::installed_size());
        }
        let st = vidcfg::state();
        if st.rec_since.is_some() || st.buffer || self.cfg.video {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
        }
        let status = if !self.cfg.video {
            tr("Désactivée : pas de raccourci vidéo, et rien ne tourne en arrière-plan.").to_string()
        } else if let Some(since) = st.rec_since {
            let secs = std::time::SystemTime::now().duration_since(since).map(|d| d.as_secs()).unwrap_or(0);
            trf("Enregistrement en cours · {0}", &[&vidcfg::clock(secs)])
        } else if st.buffer {
            trf("Replay actif : les {0} dernières secondes sont gardées. Encodeur : {1}.", &[&self.cfg.video_buffer_secs, &vidcfg::card_name(st.used)])
        } else if self.cfg.video_buffer {
            tr("Le replay démarre dès que les réglages sont enregistrés.").to_string()
        } else {
            tr("Prête : le moteur démarre dès que tu enregistres.").to_string()
        };
        let mut remove = false;
        let mut test = false;
        let busy = self.video.test.is_some() || self.video.removing.is_some();
        let v = &mut self.video;
        let c = &mut self.cfg;
        group(ui, tr("Moteur"), |ui, rows| {
            toggle_row(ui, rows, tr("Vidéo activée"), &status, &mut c.video);
            // les réglages montrent ce qui est choisi : si autre chose encode en ce moment, on le dit ici
            if !st.instead.is_empty() {
                let desc = trf("En ce moment, la vidéo est encodée par {0}. Tes réglages sont gardés : réessayer relance la vidéo, sans quitter Shirokap.", &[&vidcfg::card_name(st.used)]);
                row(ui, rows, &trf("La carte {0} ne répond pas", &[&vidcfg::card_name(st.instead)]), &desc, |ui| {
                    if pill(ui, icons::REFRESH, tr("Réessayer")).clicked() {
                        send_to_daemon("video_retry");
                    }
                });
            }
            let desc = match &v.test {
                Some((t0, _)) => trf("Test en cours… {0} s", &[&t0.elapsed().as_secs().min(10)]),
                None if v.removing.is_some() => tr("Suppression… (le replay s'arrête d'abord)").to_string(),
                None => trf("OBS {0} · {1} sur le disque.", &[&obsrt::OBS_VERSION, &human(v.size.unwrap_or(0))]),
            };
            row(ui, rows, tr("Moteur vidéo (OBS)"), &desc, |ui| {
                ui.add_enabled_ui(!busy, |ui| {
                    if pill(ui, icons::PLAY, tr("Tester")).on_hover_text(tr("Enregistre 10 secondes de l'écran avec les réglages enregistrés, puis ouvre la vidéo.")).clicked() {
                        test = true;
                    }
                    if pill(ui, icons::FOLDER, tr("Dossier")).clicked() {
                        let _ = Command::new("explorer").arg(obsrt::runtime_dir()).spawn();
                    }
                    if pill(ui, icons::TRASH, tr("Supprimer")).clicked() {
                        remove = true;
                    }
                });
            });
            if let Some((ok, m)) = &v.msg {
                row_info(ui, rows, if *ok { icons::CHECK } else { icons::ALERT }, m);
            }
        });
        if test {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(run_test());
            });
            self.video.test = Some((std::time::Instant::now(), rx));
            self.video.msg = None;
        }
        if remove {
            self.video.ask_remove = true;
        }
    }

    fn video_replay(&mut self, ui: &mut egui::Ui) {
        let c = &mut self.cfg;
        let key = if c.hotkey_clip.is_empty() { tr("le menu du tray").to_string() } else { c.hotkey_clip.clone() };
        group(ui, tr("Replay buffer"), |ui, rows| {
            toggle_row(
                ui,
                rows,
                tr("Replay buffer"),
                &trf("Les dernières secondes de l'écran restent en mémoire, jamais sur le disque : {0} les garde dans un clip.", &[&key]),
                &mut c.video_buffer,
            );
            row(ui, rows, tr("Durée des clips"), tr("Le nombre de secondes gardées dans chaque clip."), |ui| {
                segmented(ui, &mut c.video_buffer_secs, &CLIP_SECS);
            });
            row(ui, rows, tr("Mémoire maximale"), tr("La mémoire que le replay buffer peut utiliser au maximum. Une fois qu'elle est pleine, il oublie les secondes les plus anciennes et le clip est plus court. En tout, Shirokap en utilise un peu plus, pour filmer et encoder."), |ui| {
                stepper(ui, "vbuf_mb", &mut c.video_buffer_mb, 100..=8000, 50, tr("Mo"));
            });
            toggle_row(ui, rows, tr("Repartir de zéro après un clip"), tr("Un nouveau clip ne reprend pas les secondes déjà gardées dans le précédent."), &mut c.video_buffer_reset);
        });
    }

    fn video_quality(&mut self, ui: &mut egui::Ui) {
        let caps = vidcfg::caps();
        let c = &mut self.cfg;
        group(ui, tr("Qualité"), |ui, rows| {
            row_below(ui, rows, tr("Préréglage"), tr("Tous donnent une image bien nette. « Léger » convient aux PC modestes, « Qualité » filme en plus grand (avec des fichiers plus lourds)."), |ui| {
                ui.add_space(6.0);
                let mut tiles: Vec<(&str, &str, String, String)> = vidcfg::PRESETS
                    .iter()
                    .zip([icons::FEATHER, icons::SPEED, icons::SPARKLES])
                    .map(|(&(id, name, h, fps, _), icon)| (id, icon, tr(name).to_string(), format!("{} · {} {}", res_label(h), fps, tr("i/s"))))
                    .collect();
                let mut cc = c.clone();
                cc.video_preset = "custom".into();
                let p = vidcfg::params(&cc);
                tiles.push(("custom", icons::SLIDERS, tr("Personnalisé").to_string(), format!("{} · {} {}", res_label(p.height), p.fps, tr("i/s"))));
                let w = ui.available_width();
                let cols = if w >= 560.0 { 4 } else { 2 };
                let gap = 10.0;
                let tw = (w - gap * (cols as f32 - 1.0)) / cols as f32;
                let th = 100.0;
                let rows_n = tiles.len().div_ceil(cols);
                let (area, _) = ui.allocate_exact_size(vec2(w, rows_n as f32 * th + (rows_n - 1) as f32 * gap), Sense::hover());
                for (i, (id, icon, name, spec)) in tiles.iter().enumerate() {
                    let r = Rect::from_min_size(area.min + vec2((i % cols) as f32 * (tw + gap), (i / cols) as f32 * (th + gap)), vec2(tw, th));
                    if preset_tile(ui, r, c.video_preset == *id, icon, name, spec).clicked() {
                        c.video_preset = id.to_string();
                    }
                }
            });
            if c.video_preset != "custom" {
                return;
            }
            // GPU : la carte graphique trouvée sur ce PC (NVIDIA, AMD ou Intel), sinon le CPU prend le relais ;
            // une carte précise compte comme GPU
            let mut gpu = c.video_encoder != "x264";
            row(ui, rows, tr("Encodeur"), tr("GPU : la carte graphique encode, ce qui soulage beaucoup le processeur pendant un jeu (sans carte compatible, le CPU prend le relais). CPU : le processeur encode."), |ui| {
                segmented(ui, &mut gpu, &[(true, "GPU"), (false, "CPU")]);
            });
            if gpu != (c.video_encoder != "x264") {
                c.video_encoder = if gpu { "auto" } else { "x264" }.into();
            }
            // plusieurs cartes graphiques trouvées sur ce PC (ou une carte déjà choisie) : on choisit laquelle encode
            let found: Vec<&str> = ["nvenc", "amf", "qsv"].into_iter().filter(|f| caps.iter().any(|(cf, _)| cf == f)).collect();
            if gpu && (found.len() >= 2 || c.video_encoder != "auto") {
                let mut cards: Vec<(String, &str)> = vec![("auto".into(), tr("Auto"))];
                for (f, label) in [("nvenc", "NVIDIA"), ("amf", "AMD"), ("qsv", "Intel")] {
                    if found.contains(&f) || c.video_encoder == f {
                        cards.push((f.into(), label));
                    }
                }
                row(ui, rows, tr("Carte graphique"), tr("Ce PC a plusieurs cartes graphiques. Auto prend la plus adaptée (NVIDIA, puis AMD, puis Intel). Si celle choisie ne démarre pas, Shirokap passe à une autre, puis au CPU, et te prévient."), |ui| {
                    segmented(ui, &mut c.video_encoder, &cards);
                });
            }
            // le CPU ne fait que du H.264 (voir `params`) : le format choisi pour la carte graphique est gardé
            if c.video_encoder != "x264" {
                let enc = c.video_encoder.clone();
                let codec_ok = |codec: &str| caps.is_empty() || caps.iter().any(|(f, cd)| cd == codec && ((enc == "auto" && f != "x264") || *f == enc));
                let mut codecs: Vec<(String, &str)> = vec![("h264".into(), "H.264")];
                for (cd, label) in [("hevc", "HEVC"), ("av1", "AV1")] {
                    if codec_ok(cd) || c.video_codec == cd {
                        codecs.push((cd.into(), label));
                    }
                }
                row(ui, rows, tr("Format"), tr("H.264 se lit partout. HEVC et AV1 donnent des fichiers plus légers, mais certains lecteurs et sites ne les lisent pas."), |ui| {
                    segmented(ui, &mut c.video_codec, &codecs);
                });
            }
            row(ui, rows, tr("Netteté"), tr("Plus c'est net, plus les fichiers sont lourds."), |ui| {
                let opts = [(16u32, tr("Maximale")), (vidcfg::SHARP, tr("Haute")), (23, tr("Bonne")), (27, tr("Légère"))];
                // valeur écrite à la main dans la config : on prend la plus proche
                if !opts.iter().any(|o| o.0 == c.video_cq) {
                    c.video_cq = opts.iter().min_by_key(|o| o.0.abs_diff(c.video_cq)).map(|o| o.0).unwrap_or(vidcfg::SHARP);
                }
                segmented(ui, &mut c.video_cq, &opts);
            });
            row(ui, rows, tr("Images par seconde"), "", |ui| {
                segmented(ui, &mut c.video_fps, &[(30, "30"), (60, "60"), (120, "120")]);
            });
            row(ui, rows, tr("Résolution"), tr("Jamais plus grande que l'écran filmé."), |ui| {
                let opts: Vec<(u32, String)> = [720, 1080, 1440, 2160, 0].into_iter().map(|h| (h, res_label(h))).collect();
                let refs: Vec<(u32, &str)> = opts.iter().map(|(h, s)| (*h, s.as_str())).collect();
                segmented(ui, &mut c.video_height, &refs);
            });
        });
    }

    fn video_capture(&mut self, ui: &mut egui::Ui) {
        let c = &mut self.cfg;
        let mut ask = false;
        // écrans branchés : relus toutes les 3 secondes (un écran peut être branché pendant ce temps)
        let fresh = self.video.screens.as_ref().is_some_and(|(at, _)| at.elapsed().as_secs() < 3);
        if !fresh {
            self.video.screens = Some((std::time::Instant::now(), list_screens()));
        }
        let screens = self.video.screens.as_ref().map(|(_, s)| s.clone()).unwrap_or_default();
        group(ui, tr("Capture"), |ui, rows| {
            row(ui, rows, tr("Écran"), tr("L'écran à filmer : le principal, celui sous la souris au démarrage du replay ou de l'enregistrement, ou un écran précis."), |ui| {
                let label = |v: &str| -> String {
                    match v {
                        "primary" => tr("Principal").to_string(),
                        "cursor" => tr("Sous la souris").to_string(),
                        // un écran débranché : le principal le remplace en attendant
                        name => screens.iter().find(|(n, _)| n == name).map(|(_, l)| l.clone()).unwrap_or_else(|| trf("{0} (débranché)", &[&name.trim_start_matches("\\\\.\\")])),
                    }
                };
                egui::ComboBox::new("video_screen", "").width(240.0).selected_text(label(&c.video_monitor)).show_ui(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let mut opts: Vec<(String, &str)> = vec![("primary".into(), icons::MONITOR), ("cursor".into(), icons::SELECT)];
                    opts.extend(screens.iter().map(|(n, _)| (n.clone(), icons::MONITOR)));
                    for (v, icon) in opts {
                        if menu_item(ui, icon, &label(&v), c.video_monitor == v, "").clicked() {
                            c.video_monitor = v;
                        }
                    }
                });
            });
            toggle_row(ui, rows, tr("Montrer la souris"), tr("Le pointeur apparaît dans les vidéos."), &mut c.video_cursor);
            toggle_row(ui, rows, tr("Couleurs normales en HDR (forcer le SDR)"), tr("Sur un écran en HDR, les vidéos gardent les couleurs que tu vois. Désactivé : les lumières très fortes gardent leurs détails, mais tout le reste est plus sombre. Sans HDR, ça ne change rien."), &mut c.video_true_colors);
            let mut game = c.video_game;
            if toggle_row(
                ui,
                rows,
                tr("Capture de jeu"),
                tr("Pour les jeux en plein écran (ou en fenêtre sans bordure) qui apparaissent noirs ou figés dans les vidéos : Shirokap s'accroche au jeu (injection) pour le filmer directement. Désactivée : l'écran est filmé tel quel, ce qui suffit presque toujours."),
                &mut game,
            ) {
                if game {
                    ask = true; // confirmation d'abord
                } else {
                    c.video_game = false;
                }
            }
            // avec la capture de jeu seulement : un jeu en 4:3 étiré sur toute la vidéo
            ui.add_enabled_ui(c.video_game, |ui| {
                toggle_row(
                    ui,
                    rows,
                    tr("Étirer le 4:3 en 16:9"),
                    tr("Avec la capture de jeu : un jeu en 4:3 (1440×1080, 1024×768…) remplit toute la vidéo au lieu d'avoir des bandes noires sur les côtés."),
                    &mut c.video_stretch,
                );
            });
        });
        if ask {
            self.video.ask_game = true;
        }
    }

    fn video_sound(&mut self, ui: &mut egui::Ui) {
        // micros branchés : relus toutes les 3 secondes, seulement quand le micro est activé
        if self.cfg.video_mic && !self.video.mics.as_ref().is_some_and(|(at, _)| at.elapsed().as_secs() < 3) {
            self.video.mics = Some((std::time::Instant::now(), crate::audiodev::mics()));
        }
        let mics = self.video.mics.as_ref().map(|(_, m)| m.clone()).unwrap_or_default();
        let c = &mut self.cfg;
        let slider = |ui: &mut egui::Ui, v: &mut u32| slider(ui, v, 0..=200, " %");
        group(ui, tr("Son"), |ui, rows| {
            toggle_row(ui, rows, tr("Son du PC"), tr("Ce qu'on entend sur le PC : le jeu, la musique, les appels…"), &mut c.video_audio);
            ui.add_enabled_ui(c.video_audio, |ui| {
                toggle_row(
                    ui,
                    rows,
                    tr("Seulement le son du jeu"),
                    tr("Quand un jeu est en plein écran sur l'écran filmé, on n'entend que lui (pas les appels, la musique ni les notifications). Sans jeu, c'est le son de tout le PC."),
                    &mut c.video_audio_game,
                );
                row(ui, rows, tr("Volume du PC"), tr("100 % : volume inchangé."), |ui| slider(ui, &mut c.video_audio_vol));
            });
            toggle_row(ui, rows, tr("Micro"), tr("Ta voix dans les clips et les vidéos. Se règle aussi dans le menu du tray."), &mut c.video_mic);
            ui.add_enabled_ui(c.video_mic, |ui| {
                let label = |v: &str| -> String {
                    if v == "default" || v.is_empty() {
                        tr("Par défaut de Windows").to_string()
                    } else {
                        mics.iter().find(|(id, _)| id == v).map(|(_, n)| n.clone()).unwrap_or_else(|| tr("Micro débranché").to_string())
                    }
                };
                let mic = fit_list(ui, &label(&c.video_mic_device));
                row(ui, rows, tr("Micro utilisé"), tr("Celui par défaut de Windows, ou un micro précis."), |ui| {
                    egui::ComboBox::new("video_mic", "").width(240.0).selected_text(mic).show_ui(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let mut opts = vec!["default".to_string()];
                        opts.extend(mics.iter().map(|(id, _)| id.clone()));
                        for v in opts {
                            if menu_item(ui, icons::MIC, &label(&v), c.video_mic_device == v, "").clicked() {
                                c.video_mic_device = v;
                            }
                        }
                    });
                });
                row(ui, rows, tr("Volume du micro"), tr("100 % : volume inchangé."), |ui| slider(ui, &mut c.video_mic_vol));
                let desc = if crate::obsrt::has_noise_filter() {
                    tr("Enlève le souffle et les bruits de fond du micro (clavier, ventilateur).")
                } else {
                    tr("Enlève le souffle et les bruits de fond du micro (clavier, ventilateur). Le filtre se télécharge avec le moteur : il sera prêt au prochain démarrage du replay.")
                };
                toggle_row(ui, rows, tr("Réduction de bruit"), desc, &mut c.video_mic_noise);
            });
            toggle_row(
                ui,
                rows,
                tr("Pistes séparées"),
                tr("En plus du mélange (piste 1, lue partout) : le son du PC sur la piste 2 et le micro sur la piste 3, pour les régler à part au montage. Changer cette option redémarre le replay."),
                &mut c.video_tracks,
            );
        });
    }

    fn video_rec(&mut self, ui: &mut egui::Ui) {
        let c = &mut self.cfg;
        group(ui, tr("Enregistrement vidéo"), |ui, rows| {
            toggle_row(ui, rows, tr("Compte à rebours"), tr("3, 2, 1 en haut de l'écran avant de commencer. Appuie encore sur le raccourci pour annuler."), &mut c.video_countdown);
            row(ui, rows, tr("Arrêt automatique"), tr("L'enregistrement s'arrête et se sauvegarde tout seul après ce temps, au cas où tu l'oublies. 0 = désactivé. S'applique à partir du prochain enregistrement."), |ui| {
                stepper(ui, "rec_max", &mut c.video_rec_max, 0..=1440, 5, "min");
            });
            toggle_row(ui, rows, tr("Garder le PC éveillé"), tr("L'écran ne s'éteint pas et le PC ne se met pas en veille tout seul pendant un enregistrement. Le replay, lui, laisse le PC se mettre en veille."), &mut c.video_awake);
        });
    }

    fn video_after(&mut self, ui: &mut egui::Ui) {
        let c = &mut self.cfg;
        group(ui, tr("Après un clip ou un enregistrement"), |ui, rows| {
            toggle_row(
                ui,
                rows,
                tr("Aperçu flottant"),
                tr("Le clip ou la vidéo s'affiche quelques secondes dans le coin de l'écran : Copier, Lire, Dossier, Supprimer. Se règle à part de celui des captures et des GIF (Paramètres › Capture)."),
                &mut c.video_preview,
            );
            toggle_row(
                ui,
                rows,
                tr("Notification discrète"),
                tr("Un petit message en haut de l'écran confirme un clip ou un enregistrement, sans gêner le jeu. Les problèmes sont toujours signalés. Le son dépend de l'option « Bip sonore » (Capture)."),
                &mut c.video_notify,
            );
            toggle_row(ui, rows, tr("Copier le fichier"), tr("Le clip ou la vidéo est prêt à coller (Ctrl+V) dans un message ou un dossier. Il remplace ce que tu avais copié."), &mut c.video_copy);
            let k = |s: &str| if s.is_empty() { tr("aucun").to_string() } else { s.to_string() };
            row_info(ui, rows, icons::KEYBOARD, &trf("{0} : garder un clip  ·  {1} : démarrer / arrêter l'enregistrement  ·  à changer dans Raccourcis", &[&k(&c.hotkey_clip), &k(&c.hotkey_record)]));
        });
    }

    /// Dépannage : le journal d'OBS (comme celui de Shirokap dans Système) et la vidéo du test.
    fn video_troubleshoot(&mut self, ui: &mut egui::Ui) {
        // le journal d'OBS, et le compte rendu du dernier test
        let files = [log_dir().join("obs.log"), log_dir().join("obs.old.log"), log_dir().join("video-test.txt")];
        let size: u64 = files.iter().filter_map(|p| std::fs::metadata(p).ok()).map(|m| m.len()).sum();
        let test = obsrt::test_file();
        let test_size = std::fs::metadata(&test).map(|m| m.len()).ok();
        let busy = self.video.test.is_some() || self.video.removing.is_some();
        let mut act = None;
        let mut del_test = false;
        group(ui, tr("Dépannage"), |ui, rows| {
            row_below(
                ui,
                rows,
                tr("Journal d'OBS"),
                tr("Les détails du moteur vidéo (démarrage, encodeur, son, capture de jeu). Joins-le avec le journal de Shirokap quand tu signales un souci de vidéo. Il repart de zéro à chaque démarrage du moteur."),
                |ui| {
                    let has = size > 0;
                    let clear_label = if has { format!("{} ({})", tr("Vider le journal"), human(size)) } else { tr("Vider le journal").to_string() };
                    act = super::settings::log_actions(
                        ui,
                        tr("Ouvrir le journal d'OBS"),
                        &clear_label,
                        has,
                        tr("Efface le journal d'OBS. Il ne grossit pas à l'infini : au-delà de 512 Ko, il repart de zéro en gardant une seule ancienne version. Il est aussi vidé à chaque démarrage du moteur vidéo."),
                        tr("Garde une copie datée du journal d'OBS actuel (obs-backup-date.log) dans le même dossier, puis repart d'un journal vide. Une seule sauvegarde est gardée : la précédente est remplacée. Ton nom d'utilisateur Windows y est masqué."),
                    );
                },
            );
            let desc = match test_size {
                Some(t) => trf("Enregistrée avec « Tester » ({0}).", &[&human(t)]),
                None => tr("Aucune pour l'instant : « Tester » en enregistre une.").to_string(),
            };
            row(ui, rows, tr("Vidéo du test"), &desc, |ui| {
                ui.add_enabled_ui(test_size.is_some() && !busy, |ui| {
                    // ouvrir, puis supprimer (en rouge) tout au bout, comme pour le journal
                    if pill(ui, icons::PLAY, tr("Ouvrir")).clicked() {
                        let _ = Command::new("explorer").arg(&test).spawn();
                    }
                    if tinted_pill(ui, icons::TRASH, tr("Supprimer"), danger(ui)).clicked() {
                        del_test = true;
                    }
                });
            });
            if let Some(m) = &self.video.clean_msg {
                row_info(ui, rows, icons::CHECK, m);
            }
        });
        match act {
            Some(0) => {
                // journal absent (vidé, ou moteur pas encore démarré) : on le crée vide, sinon le Bloc-notes demande
                let _ = std::fs::create_dir_all(log_dir());
                let _ = std::fs::OpenOptions::new().create(true).append(true).open(&files[0]);
                let _ = Command::new("notepad").arg(&files[0]).spawn();
            }
            Some(1) => {
                let _ = std::fs::create_dir_all(log_dir());
                let _ = Command::new("explorer").arg(log_dir()).spawn();
            }
            Some(2) => {
                if let Some(name) = backup_obs_log() {
                    self.video.clean_msg = Some(trf("Journal d'OBS sauvegardé dans « {0} »", &[&name]));
                }
            }
            Some(3) => self.video.ask_logs = true,
            _ => {}
        }
        self.video.ask_test |= del_test;
    }

    fn video_dialogs(&mut self, ctx: &egui::Context) {
        if self.video.ask_game {
            let lines = [
                tr("Shirokap s'accroche alors au jeu pour le filmer, comme OBS. Certains anti-triches peuvent bloquer cette capture ou la signaler."),
                tr("Tu l'actives sous ta propre responsabilité : Shirokap ne peut pas être tenu responsable des conséquences."),
            ];
            match confirm_dialog(ctx, "video_game", icons::GAMEPAD, tr("Activer la capture de jeu par injection ?"), &lines, tr("Activer quand même"), false) {
                Some(true) => {
                    self.video.ask_game = false;
                    self.cfg.video_game = true;
                }
                Some(false) => self.video.ask_game = false,
                None => {}
            }
        }
        if self.video.ask_logs {
            let lines = [tr("Il sert seulement à comprendre un problème d'enregistrement : si on te l'a demandé, envoie-le avant de le vider."), tr("Un nouveau journal commence au prochain démarrage du moteur vidéo.")];
            match confirm_dialog(ctx, "video_logs", icons::TRASH, tr("Vider le journal d'OBS ?"), &lines, tr("Vider"), true) {
                Some(true) => {
                    self.video.ask_logs = false;
                    clear_obs_log();
                    self.video.clean_msg = Some(tr("Journal d'OBS vidé.").to_string());
                }
                Some(false) => self.video.ask_logs = false,
                None => {}
            }
        }
        if self.video.ask_test {
            let lines = [tr("Elle sert seulement à vérifier que l'enregistrement marche. Tu pourras refaire un test quand tu voudras.")];
            match confirm_dialog(ctx, "video_test_del", icons::TRASH, tr("Supprimer la vidéo du test ?"), &lines, tr("Supprimer"), true) {
                Some(true) => {
                    self.video.ask_test = false;
                    let p = obsrt::test_file();
                    let _ = std::fs::remove_file(&p);
                    let _ = std::fs::remove_file(thumb_path(&p));
                    let _ = std::fs::remove_file(crate::vdec::meta_path(&p));
                    self.video.clean_msg = Some(tr("Vidéo du test supprimée.").to_string());
                }
                Some(false) => self.video.ask_test = false,
                None => {}
            }
        }
        if self.video.ask_remove {
            let lines = [tr("La vidéo sera désactivée. Tes clips et tes vidéos restent dans ton dossier."), tr("Tu pourras le télécharger à nouveau plus tard.")];
            match confirm_dialog(ctx, "video_remove", icons::TRASH, tr("Supprimer le moteur vidéo ?"), &lines, tr("Supprimer"), true) {
                Some(true) => {
                    self.video.ask_remove = false;
                    // la vidéo est coupée tout de suite : le tray arrête l'enregistreur, puis on supprime
                    self.save_now(|c| c.video = false);
                    let (tx, rx) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        let _ = tx.send(obsrt::uninstall_wait());
                    });
                    self.video.removing = Some(rx);
                    self.video.msg = None;
                }
                Some(false) => self.video.ask_remove = false,
                None => {}
            }
        }
    }
}

/// Vide le journal d'OBS et le compte rendu du dernier test.
fn clear_obs_log() {
    drop_logs(&["obs.log", "obs.old.log", "video-test.txt"]);
}

/// Taille du journal d'OBS, s'il reste d'une version où il grossissait sans limite (il ne dépasse plus 1 Mo
/// depuis). Le replay l'efface tout seul en démarrant : rien à signaler s'il est activé.
pub(crate) fn old_obs_log(cfg: &Config) -> Option<u64> {
    let size: u64 = OBS_LOGS.iter().filter_map(|f| std::fs::metadata(log_dir().join(f)).ok()).map(|m| m.len()).sum();
    (size > 10 << 20 && !(cfg.video && cfg.video_buffer)).then_some(size)
}

/// Durées proposées pour les clips, en secondes (aussi dans les réglages rapides).
pub(super) const CLIP_SECS: [(u32, &str); 5] = [(15, "15 s"), (30, "30 s"), (60, "1 min"), (120, "2 min"), (300, "5 min")];

const OBS_LOGS: [&str; 2] = ["obs.log", "obs.old.log"];

pub(crate) fn drop_obs_logs() {
    drop_logs(&OBS_LOGS);
}

fn drop_logs(files: &[&str]) {
    for f in files {
        let p = log_dir().join(f);
        // encore ouvert par l'enregistreur : on le vide au lieu de le supprimer
        if std::fs::remove_file(&p).is_err() {
            let _ = std::fs::OpenOptions::new().write(true).open(&p).and_then(|f| f.set_len(0));
        }
    }
}

/// Range le journal d'OBS (et le compte rendu du dernier test) dans une copie datée, à côté
/// (obs-backup-date.log, la précédente remplacée), puis repart d'un journal vide. Le nom d'utilisateur
/// Windows y est masqué. Renvoie son nom.
fn backup_obs_log() -> Option<String> {
    let mut all = Vec::new();
    for f in ["video-test.txt", "obs.old.log", "obs.log"] {
        if let Ok(b) = std::fs::read(log_dir().join(f)) {
            all.extend_from_slice(&b);
        }
    }
    if all.is_empty() {
        return None;
    }
    if let Ok(rd) = std::fs::read_dir(log_dir()) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with("obs-backup-") && n.ends_with(".log") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    let name = format!("obs-backup-{}.log", chrono::Local::now().format("%Y-%m-%d_%H-%M-%S"));
    std::fs::write(log_dir().join(&name), hide_user(&String::from_utf8_lossy(&all), &user_name())).ok()?;
    clear_obs_log();
    Some(name)
}

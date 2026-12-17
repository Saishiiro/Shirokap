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
    /// test d'enregistrement en cours : sa fin (encodeur utilisé et poids, ou l'erreur)
    test: Option<(std::time::Instant, Job<(String, u64)>)>,
    /// dernier message : réussi ?, texte
    msg: Option<(bool, String)>,
    /// place prise par le moteur installé (calculée une fois)
    size: Option<u64>,
    /// confirmations ouvertes : capture de jeu, suppression du moteur
    ask_game: bool,
    ask_remove: bool,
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

/// Taille de l'écran principal (pixels réels), pour estimer le poids des vidéos.
fn screen_size() -> (u32, u32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    if w > 0 && h > 0 {
        (w as u32, h as u32)
    } else {
        (1920, 1080)
    }
}

/// « ≈ 110 Mo/min » : poids d'une minute de vidéo.
fn per_min(p: &vidcfg::Params, base: (u32, u32)) -> String {
    let mb = vidcfg::est_mbps(p, base) * 60.0 / 8.0;
    trf("≈ {0}/min", &[&human((mb * 1e6) as u64)])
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

/// Tuile d'un preset : icône, nom, définition et cadence, poids d'une minute.
fn preset_tile(ui: &mut egui::Ui, rect: Rect, on: bool, icon: &str, name: &str, spec: &str, est: &str) -> egui::Response {
    let resp = ui.interact(rect, ui.id().with(("preset", name)), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let v = ui.visuals().clone();
    let acc = accent_of(&v);
    let hk = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), anim::HOVER);
    let k = ui.ctx().animate_bool_with_time(resp.id.with("on"), on, 0.2);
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
    p.text(pos2(inner.min.x, y + 38.0), Align2::LEFT_TOP, est, FontId::proportional(12.5), v.weak_text_color());
    resp
}

impl App {
    /// Change un réglage tout de suite (sans passer par « Enregistrer ») : sur le disque et ici.
    fn save_now(&mut self, f: impl Fn(&mut Config)) {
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
                Ok((enc, size)) => {
                    let _ = Command::new("explorer").arg(obsrt::test_file()).spawn(); // la vidéo s'ouvre dans le lecteur par défaut
                    let fam = vidcfg::family(&enc);
                    let name = if fam == "x264" { tr("processeur (x264)").to_string() } else { vidcfg::family_name(fam).to_string() };
                    (true, trf("Réussi : {0} enregistrées avec {1}.", &[&human(size), &name]))
                }
                Err(e) => {
                    log(&format!("video test: {e}"));
                    (false, tr("Le test a échoué. Le détail est dans le journal (obs.log et shirokap.log).").to_string())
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
        let base = screen_size();
        ui.add_enabled_ui(self.cfg.video, |ui| {
            self.video_replay(ui, base);
            self.video_quality(ui, base);
            self.video_capture(ui);
            self.video_after(ui);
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
                    ui.label(egui::RichText::new(tr("Garde un clip des dernières secondes d'un simple raccourci, ou enregistre ton écran.")).color(v.weak_text_color()));
                });
            });
            ui.add_space(14.0);
            for (icon, text) in [
                (icons::EXPORT, trf("Le moteur d'OBS Studio (logiciel libre) se télécharge une seule fois depuis ses versions officielles : environ {0}, vérifié par son empreinte.", &[&human(obsrt::OBS_SIZE)])),
                (icons::FOLDER, trf("Environ {0} restent sur le disque. Tu peux le supprimer à tout moment.", &[&human(56_000_000)])),
                (icons::MEMORY, tr("Il ne tourne que pendant le replay ou un enregistrement : le reste du temps, Shirokap reste aussi léger qu'avant.").to_string()),
            ] {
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
                    tr("Vérifié. Installation des fichiers utiles…").to_string()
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
        if self.video.size.is_none() {
            self.video.size = Some(obsrt::installed_size());
        }
        let st = vidcfg::state();
        if st.rec_since.is_some() || st.buffer || self.cfg.video {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
        }
        let status = if !self.cfg.video {
            tr("Coupée : aucun raccourci vidéo, rien ne tourne.").to_string()
        } else if let Some(since) = st.rec_since {
            let secs = std::time::SystemTime::now().duration_since(since).map(|d| d.as_secs()).unwrap_or(0);
            trf("Enregistrement en cours · {0}", &[&vidcfg::clock(secs)])
        } else if st.buffer {
            trf("Replay actif : les {0} dernières secondes sont gardées.", &[&self.cfg.video_buffer_secs])
        } else if self.cfg.video_buffer {
            tr("Le replay démarre dès que les réglages sont enregistrés.").to_string()
        } else {
            tr("Prête : le moteur démarre avec un enregistrement.").to_string()
        };
        let mut remove = false;
        let mut test = false;
        let busy = self.video.test.is_some() || self.video.removing.is_some();
        let v = &mut self.video;
        let c = &mut self.cfg;
        group(ui, tr("Moteur"), |ui, rows| {
            toggle_row(ui, rows, tr("Vidéo activée"), &status, &mut c.video);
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

    fn video_replay(&mut self, ui: &mut egui::Ui, base: (u32, u32)) {
        let p = vidcfg::params(&self.cfg);
        let c = &mut self.cfg;
        let key = if c.hotkey_clip.is_empty() { tr("le menu du tray").to_string() } else { c.hotkey_clip.clone() };
        group(ui, tr("Replay"), |ui, rows| {
            toggle_row(
                ui,
                rows,
                tr("Replay en continu"),
                &trf("Les dernières secondes de l'écran restent en mémoire, jamais sur le disque : {0} les garde dans un clip.", &[&key]),
                &mut c.video_buffer,
            );
            row(ui, rows, tr("Durée gardée"), tr("La longueur d'un clip."), |ui| {
                segmented(ui, &mut c.video_buffer_secs, &[(15, "15 s"), (30, "30 s"), (60, "1 min"), (120, "2 min"), (300, "5 min")]);
            });
            let need = vidcfg::est_buffer_mb(&p, base, c.video_buffer_secs);
            let desc = if need > c.video_buffer_mb {
                trf("Avec ces réglages, environ {0} seraient utiles : les clips seront plus courts que prévu.", &[&human(need as u64 * 1_000_000)])
            } else {
                trf("Environ {0} suffisent pour cette durée avec ces réglages (selon ce qui bouge à l'écran).", &[&human(need as u64 * 1_000_000)])
            };
            row(ui, rows, tr("Mémoire maximale"), &desc, |ui| {
                stepper(ui, "vbuf_mb", &mut c.video_buffer_mb, 100..=8000, 50, tr("Mo"));
            });
            toggle_row(ui, rows, tr("Repartir de zéro après un clip"), tr("Un nouveau clip ne reprend pas les secondes déjà gardées dans le précédent."), &mut c.video_buffer_reset);
        });
    }

    fn video_quality(&mut self, ui: &mut egui::Ui, base: (u32, u32)) {
        let caps = vidcfg::caps();
        let c = &mut self.cfg;
        group(ui, tr("Qualité"), |ui, rows| {
            row_below(ui, rows, tr("Préréglage"), tr("Le débit suit ce qui bouge à l'écran : les poids sont des ordres d'idée."), |ui| {
                ui.add_space(6.0);
                let mut tiles: Vec<(&str, &str, String, String, String)> = vidcfg::PRESETS
                    .iter()
                    .zip([icons::FEATHER, icons::SPEED, icons::SPARKLES])
                    .map(|(&(id, name, h, fps, cq), icon)| {
                        let p = vidcfg::Params { height: h, fps, codec: "h264".into(), encoder: "auto".into(), cq };
                        (id, icon, tr(name).to_string(), format!("{} · {} {}", res_label(h), fps, tr("i/s")), per_min(&p, base))
                    })
                    .collect();
                let mut cc = c.clone();
                cc.video_preset = "custom".into();
                let p = vidcfg::params(&cc);
                tiles.push(("custom", icons::SLIDERS, tr("Personnalisé").to_string(), format!("{} · {} {}", res_label(p.height), p.fps, tr("i/s")), per_min(&p, base)));
                let w = ui.available_width();
                let cols = if w >= 560.0 { 4 } else { 2 };
                let gap = 10.0;
                let tw = (w - gap * (cols as f32 - 1.0)) / cols as f32;
                let th = 118.0;
                let rows_n = tiles.len().div_ceil(cols);
                let (area, _) = ui.allocate_exact_size(vec2(w, rows_n as f32 * th + (rows_n - 1) as f32 * gap), Sense::hover());
                for (i, (id, icon, name, spec, est)) in tiles.iter().enumerate() {
                    let r = Rect::from_min_size(area.min + vec2((i % cols) as f32 * (tw + gap), (i / cols) as f32 * (th + gap)), vec2(tw, th));
                    if preset_tile(ui, r, c.video_preset == *id, icon, name, spec, est).clicked() {
                        c.video_preset = id.to_string();
                    }
                }
            });
            if c.video_preset != "custom" {
                return;
            }
            // encodeurs trouvés sur ce PC (tous proposés tant qu'OBS n'a jamais tourné ici)
            let has = |fam: &str| caps.is_empty() || caps.iter().any(|(f, _)| f == fam);
            let mut encs: Vec<(String, &str)> = vec![("auto".into(), tr("Auto"))];
            for (fam, label) in [("nvenc", "NVIDIA"), ("amf", "AMD"), ("qsv", "Intel")] {
                if has(fam) || c.video_encoder == fam {
                    encs.push((fam.into(), label));
                }
            }
            encs.push(("x264".into(), tr("Processeur")));
            row(ui, rows, tr("Encodeur"), tr("Auto choisit la carte graphique (bien plus léger pour le processeur pendant un jeu), sinon le processeur."), |ui| {
                segmented(ui, &mut c.video_encoder, &encs);
            });
            if c.video_encoder == "x264" {
                c.video_codec = "h264".into();
            } else {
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
            row(ui, rows, tr("Netteté"), tr("Plus net : des fichiers plus lourds."), |ui| {
                let opts = [(16u32, tr("Maximale")), (19, tr("Haute")), (23, tr("Bonne")), (27, tr("Légère"))];
                // valeur écrite à la main dans la config : on prend la plus proche
                if !opts.iter().any(|o| o.0 == c.video_cq) {
                    c.video_cq = opts.iter().min_by_key(|o| o.0.abs_diff(c.video_cq)).map(|o| o.0).unwrap_or(23);
                }
                segmented(ui, &mut c.video_cq, &opts);
            });
            row(ui, rows, tr("Images par seconde"), "", |ui| {
                segmented(ui, &mut c.video_fps, &[(30, "30"), (60, "60"), (120, "120")]);
            });
            row(ui, rows, tr("Définition"), tr("Jamais plus grande que l'écran filmé."), |ui| {
                let opts: Vec<(u32, String)> = [720, 1080, 1440, 2160, 0].into_iter().map(|h| (h, res_label(h))).collect();
                let refs: Vec<(u32, &str)> = opts.iter().map(|(h, s)| (*h, s.as_str())).collect();
                segmented(ui, &mut c.video_height, &refs);
            });
        });
    }

    fn video_capture(&mut self, ui: &mut egui::Ui) {
        let c = &mut self.cfg;
        let mut ask = false;
        group(ui, tr("Capture"), |ui, rows| {
            row(ui, rows, tr("Écran"), tr("L'écran filmé, choisi au démarrage du replay ou de l'enregistrement."), |ui| {
                segmented(ui, &mut c.video_monitor, &[("primary".to_string(), tr("Principal")), ("cursor".to_string(), tr("Sous la souris"))]);
            });
            toggle_row(ui, rows, tr("Montrer la souris"), tr("Le pointeur apparaît dans les vidéos."), &mut c.video_cursor);
            let mut game = c.video_game;
            if toggle_row(
                ui,
                rows,
                tr("Capture de jeu"),
                tr("Plus fluide dans certains jeux en plein écran, en s'accrochant au jeu (injection). Désactivée : l'écran est filmé tel quel, ce qui suffit presque toujours."),
                &mut game,
            ) {
                if game {
                    ask = true; // confirmation d'abord
                } else {
                    c.video_game = false;
                }
            }
        });
        if ask {
            self.video.ask_game = true;
        }
    }

    fn video_after(&mut self, ui: &mut egui::Ui) {
        let c = &mut self.cfg;
        group(ui, tr("Notification"), |ui, rows| {
            toggle_row(
                ui,
                rows,
                tr("Notification discrète"),
                tr("Une petite pilule en haut de l'écran confirme un clip ou un enregistrement, sans gêner le jeu. Les problèmes sont toujours signalés ; le bip suit « Bip sonore » (Capture)."),
                &mut c.video_notify,
            );
            let k = |s: &str| if s.is_empty() { tr("aucun").to_string() } else { s.to_string() };
            row_info(ui, rows, icons::KEYBOARD, &trf("{0} : garder un clip  ·  {1} : démarrer / arrêter l'enregistrement  ·  à changer dans Raccourcis", &[&k(&c.hotkey_clip), &k(&c.hotkey_record)]));
        });
    }

    fn video_dialogs(&mut self, ctx: &egui::Context) {
        if self.video.ask_game {
            let lines = [
                tr("Shirokap s'accroche alors au jeu pour le filmer, comme OBS. Certains anti-triche peuvent la bloquer ou la signaler."),
                tr("Tu l'actives sous ta responsabilité : Shirokap ne peut pas être tenu responsable des conséquences."),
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
        if self.video.ask_remove {
            let lines = [tr("La vidéo sera coupée. Tes clips et tes vidéos restent dans ton dossier."), tr("Tu pourras le télécharger à nouveau plus tard.")];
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

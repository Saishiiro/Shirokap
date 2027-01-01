// Page des paramètres (par rubriques) et réinitialisations.
use super::*;

/// Disque du dossier choisi : son nom (« C: »), place libre et totale.
type Space = Option<(String, u64, u64)>;
/// La dernière lecture : (dossier, heure, réponse, lecture en cours).
struct Disk(String, Option<std::time::Instant>, Space, bool);
static DISK: std::sync::Mutex<Disk> = std::sync::Mutex::new(Disk(String::new(), None, None, false));

/// La place sur le disque de ce dossier. Lue à part, toutes les 5 s au plus : un disque réseau absent peut
/// mettre des secondes à répondre, la fenêtre ne doit pas l'attendre.
fn disk_of(ctx: &egui::Context, dir: &str) -> Space {
    let lock = || DISK.lock().unwrap_or_else(|e| e.into_inner());
    let mut d = lock();
    if !d.3 && (d.0 != dir || d.1.is_none_or(|t| t.elapsed().as_secs() >= 5)) {
        d.0 = dir.to_string();
        d.3 = true;
        let (dir, ctx) = (PathBuf::from(dir), ctx.clone());
        std::thread::spawn(move || {
            let space = match (dir.components().next(), disk_space(&dir)) {
                (Some(std::path::Component::Prefix(p)), Some((free, total))) => Some((p.as_os_str().to_string_lossy().into_owned(), free, total)),
                _ => None,
            };
            let mut d = lock();
            (d.1, d.2, d.3) = (Some(std::time::Instant::now()), space, false);
            ctx.request_repaint();
        });
    }
    d.2.clone()
}

impl App {
    // ----- paramètres -----
    pub(super) fn settings_ui(&mut self, ui: &mut egui::Ui) {
        // fenêtre étroite : les rubriques se réduisent à leurs tuiles (leur nom s'affiche au survol)
        let compact = ui.available_width() < 760.0;
        egui::SidePanel::left("set_nav")
            .exact_width(if compact { 48.0 } else { 210.0 })
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::none())
            .show_inside(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (c, i, name) in [
                    (SetCat::Quick, icons::SLIDERS, tr("Réglages rapides")),
                    (SetCat::Shortcuts, icons::KEYBOARD, tr("Raccourcis")),
                    (SetCat::Capture, icons::CAMERA, tr("Capture")),
                    (SetCat::Video, icons::VIDEO, tr("Vidéo")),
                    (SetCat::Files, icons::FOLDER, tr("Fichiers")),
                    (SetCat::Look, icons::PALETTE, tr("Apparence")),
                    (SetCat::Privacy, icons::SHIELD, tr("Confidentialité")),
                    (SetCat::System, icons::SYSTEM, tr("Système")),
                ] {
                    if compact {
                        cat_tile(ui, &mut self.set_cat, c, i, name, cat_tint(c as usize));
                    } else {
                        cat_item(ui, &mut self.set_cat, c, i, name, cat_tint(c as usize));
                    }
                }
                ui.add_space(14.0);
                // remet toutes les rubriques à zéro (rien n'est appliqué avant « Enregistrer »)
                let text = if compact { icons::RESET.to_string() } else { ic(icons::RESET, tr("Tout réinitialiser")) };
                let reset = egui::Button::new(egui::RichText::new(text).size(13.5))
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE)
                    .rounding(18.0);
                if ui
                    .add(reset)
                    .on_hover_ui(|ui| {
                        if compact {
                            ui.strong(tr("Tout réinitialiser"));
                        }
                        ui.label(tr("Remet TOUS les réglages de TOUTES les rubriques à leur valeur d'origine. Rien n'est appliqué tant que tu n'as pas cliqué sur « Enregistrer » (« Annuler » permet de revenir en arrière)."));
                    })
                    .clicked()
                {
                    let prev = std::mem::take(&mut self.cfg);
                    self.undo_next = Some(Undo::Cfg(Box::new(prev)));
                    self.status = ic(icons::RESET, tr("Tous les réglages ont été réinitialisés : pense à enregistrer"));
                }
            });
        // changement de rubrique : le contenu arrive en fondu depuis la droite
        if self.set_cat != self.shown_cat {
            self.shown_cat = self.set_cat;
            self.cat_at = Instant::now();
        }
        let k = ease_out(crate::motion::k(self.cat_at, anim::PAGE));
        if k < 1.0 {
            ui.ctx().request_repaint();
        }
        let pad = egui::Margin { left: if compact { 10.0 } else { 18.0 } + 28.0 * (1.0 - k), right: 0.0, top: 0.0, bottom: 0.0 };
        egui::Frame::none().inner_margin(pad).show(ui, |ui| {
            ui.multiply_opacity(k);
            egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
                // marge à droite pour la barre de défilement, qui flotte par-dessus le contenu
                ui.set_max_width(ui.available_width() - 14.0);
                match self.set_cat {
                    SetCat::Quick => self.set_quick(ui),
                    SetCat::Shortcuts => self.set_shortcuts(ui),
                    SetCat::Capture => self.set_capture(ui),
                    SetCat::Video => self.set_video(ui),
                    SetCat::Files => self.set_files(ui),
                    SetCat::Look => self.set_look(ui),
                    SetCat::Privacy => self.set_privacy(ui),
                    SetCat::System => self.set_system(ui),
                }
                ui.add_space(70.0); // place pour la pilule d'enregistrement, qui flotte en bas
            });
        });
    }

    /// Remet à leur valeur d'origine les réglages d'une rubrique (à enregistrer ensuite avec le bouton du bas).
    pub(super) fn reset_cat(&mut self, cat: SetCat) {
        let d = Config::default();
        self.undo_next = Some(Undo::Cfg(Box::new(self.cfg.clone())));
        let c = &mut self.cfg;
        match cat {
            SetCat::Shortcuts => {
                c.hotkey = d.hotkey;
                c.hotkey_region = d.hotkey_region;
                c.hotkey_window = d.hotkey_window;
                c.hotkey_last_region = d.hotkey_last_region;
                c.hotkey_gallery = d.hotkey_gallery;
                c.hotkey_region_clip = d.hotkey_region_clip;
                c.hotkey_picker = d.hotkey_picker;
                c.hotkey_ocr = d.hotkey_ocr;
                c.hotkey_gif = d.hotkey_gif;
                c.hotkey_clip = d.hotkey_clip;
                c.hotkey_record = d.hotkey_record;
            }
            SetCat::Capture => {
                c.monitor_mode = d.monitor_mode;
                c.target_width = d.target_width;
                c.delay_secs = d.delay_secs;
                c.cursor = d.cursor;
                c.loupe = d.loupe;
                c.gif_fps = d.gif_fps;
                c.gif_cursor = d.gif_cursor;
                c.gif_countdown = d.gif_countdown;
                c.gif_estimate = d.gif_estimate;
                c.interval_secs = d.interval_secs;
                c.clipboard = d.clipboard;
                c.flash = d.flash;
                c.preview = d.preview;
                c.sound = d.sound;
            }
            SetCat::Video => {
                // l'activation et le moteur installé ne changent pas
                c.video_buffer = d.video_buffer;
                c.video_buffer_secs = d.video_buffer_secs;
                c.video_buffer_mb = d.video_buffer_mb;
                c.video_buffer_reset = d.video_buffer_reset;
                c.video_preview = d.video_preview;
                c.video_preset = d.video_preset;
                c.video_encoder = d.video_encoder;
                c.video_codec = d.video_codec;
                c.video_cq = d.video_cq;
                c.video_fps = d.video_fps;
                c.video_height = d.video_height;
                c.video_monitor = d.video_monitor;
                c.video_stretch = d.video_stretch;
                c.video_audio = d.video_audio;
                c.video_audio_game = d.video_audio_game;
                c.video_audio_vol = d.video_audio_vol;
                c.video_mic = d.video_mic;
                c.video_mic_device = d.video_mic_device;
                c.video_mic_vol = d.video_mic_vol;
                c.video_mic_noise = d.video_mic_noise;
                c.video_tracks = d.video_tracks;
                c.video_cursor = d.video_cursor;
                c.video_true_colors = d.video_true_colors;
                c.video_game = d.video_game;
                c.video_notify = d.video_notify;
                c.video_countdown = d.video_countdown;
                c.video_rec_max = d.video_rec_max;
                c.video_awake = d.video_awake;
                c.video_copy = d.video_copy;
            }
            SetCat::Files => {
                c.save_dir = d.save_dir;
                c.name_template = d.name_template;
                c.format = d.format;
                c.jpg_quality = d.jpg_quality;
                c.png_level = d.png_level;
                c.folder_per_kind = d.folder_per_kind;
                c.folder_per_window = d.folder_per_window;
                c.folder_per_month = d.folder_per_month;
                c.cleanup_days = d.cleanup_days;
                c.editor = d.editor;
            }
            SetCat::Look => {
                c.theme = d.theme;
                c.accent = d.accent;
                c.accent_auto = d.accent_auto;
                c.slide_secs = d.slide_secs;
                c.slide_gif_full = d.slide_gif_full;
                c.tray_menu = d.tray_menu;
                c.gallery_home = d.gallery_home;
                c.palette_recent = d.palette_recent;
                c.no_anim = d.no_anim;
            }
            SetCat::Privacy => {
                c.blocklist = d.blocklist;
                c.blocklist_video = d.blocklist_video;
                c.blocklist_mute = d.blocklist_mute;
            }
            SetCat::System => {
                c.language = d.language;
                c.open_at_launch = d.open_at_launch;
            }
            // (pas de bouton sur cette page : ses réglages sont ceux des autres rubriques)
            SetCat::Quick => {}
        }
        self.status = ic(icons::RESET, tr("Rubrique réinitialisée : pense à enregistrer"));
    }

    /// Choisit un fichier de réglages exporté et le reprend, à enregistrer ensuite avec la pilule du bas.
    /// Renvoie si des réglages ont été repris.
    pub(super) fn import_config(&mut self) -> bool {
        let Some(p) = rfd::FileDialog::new().add_filter(tr("Configuration"), &["toml"]).pick_file() else { return false };
        match std::fs::read_to_string(p).ok().and_then(|s| Config::parse(&s).ok()) {
            Some(c) => {
                self.cfg = c;
                true
            }
            None => {
                self.status = ic(icons::ALERT, tr("Ce fichier de réglages n'a pas pu être lu : rien n'a changé."));
                false
            }
        }
    }

    /// Bouton discret en bas de chaque rubrique : remet seulement cette rubrique à zéro.
    pub(super) fn reset_row(&mut self, ui: &mut egui::Ui, cat: SetCat) {
        if ghost(ui, icons::RESET, tr("Rétablir les valeurs par défaut de cette rubrique"))
            .on_hover_text(tr("Remet uniquement les réglages de cette page à leur valeur d'origine. Rien n'est appliqué tant que tu n'as pas cliqué sur « Enregistrer »."))
            .clicked()
        {
            self.reset_cat(cat);
        }
        ui.add_space(8.0);
    }

    pub(super) fn set_shortcuts(&mut self, ui: &mut egui::Ui) {
        page_head(ui, icons::KEYBOARD, tr("Raccourcis"), tr("Des touches ou combinaisons qui fonctionnent partout dans Windows. Écris-les dans le champ, ou clique sur « Enregistrer » puis appuie sur les touches."));
        let rec = &mut self.recording;
        let c = &mut self.cfg;
        group(ui, tr("Capture"), |ui, rows| {
            hotkey_row(ui, rows, tr("Capture"), &mut c.hotkey, rec, 0);
            hotkey_row(ui, rows, tr("Zone (sélection)"), &mut c.hotkey_region, rec, 1);
            hotkey_row(ui, rows, tr("Fenêtre active"), &mut c.hotkey_window, rec, 2);
            hotkey_row(ui, rows, tr("Dernière zone"), &mut c.hotkey_last_region, rec, 3);
            hotkey_row(ui, rows, tr("Zone → presse-papiers"), &mut c.hotkey_region_clip, rec, 5);
            hotkey_row(ui, rows, tr("Pipette (couleur)"), &mut c.hotkey_picker, rec, 6);
            hotkey_row(ui, rows, tr("Zone → texte (OCR)"), &mut c.hotkey_ocr, rec, 7);
            hotkey_row(ui, rows, tr("Zone → GIF"), &mut c.hotkey_gif, rec, 8);
        });
        group(ui, tr("Vidéo"), |ui, rows| {
            hotkey_row(ui, rows, tr("Garder un clip"), &mut c.hotkey_clip, rec, 9);
            hotkey_row(ui, rows, tr("Démarrer / arrêter l'enregistrement"), &mut c.hotkey_record, rec, 10);
            if !c.video {
                row_info(ui, rows, icons::INFO, tr("Ces deux raccourcis ne marchent qu'une fois la vidéo activée (Paramètres › Vidéo)."));
            }
        });
        group(ui, tr("Application"), |ui, rows| {
            hotkey_row(ui, rows, tr("Ouvrir la galerie"), &mut c.hotkey_gallery, rec, 4);
        });
        ui.horizontal_wrapped(|ui| {
            ui.add_space(4.0);
            ui.label(egui::RichText::new(icons::INFO).color(ui.visuals().weak_text_color()));
            ui.label(egui::RichText::new(tr("Une touche seule fonctionne (F7, Pause, P…), tout comme une combinaison (Ctrl, Alt, Shift ou Win + une touche). Laisse un champ vide pour désactiver le raccourci.")).size(13.0).color(ui.visuals().weak_text_color()));
        });
        // limite de Windows : un programme normal ne reçoit pas les touches tapées dans une appli
        // lancée en administrateur (Gestionnaire des tâches, certains jeux ou anti-triche)
        if !self.elevated {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(icons::SHIELD).color(ui.visuals().weak_text_color()));
                ui.label(egui::RichText::new(tr("Les raccourcis ne fonctionnent pas quand une application lancée en tant qu'administrateur est au premier plan (Gestionnaire des tâches, certains jeux) : c'est une protection de Windows. Utilise alors le menu du tray, ou active « En tant qu'administrateur » dans Système › Démarrage.")).size(13.0).color(ui.visuals().weak_text_color()));
            });
        }
        ui.add_space(18.0);
        group(ui, tr("Dans la galerie"), |ui, rows| {
            for (icon, l) in [
                (icons::GALLERY, tr("Clic : ouvrir  ·  Ctrl+clic : sélectionner  ·  clic droit : menu  ·  glisser des fichiers dessus : les importer")),
                (icons::KEYBOARD, tr("Ctrl+A : tout sélectionner  ·  Suppr : corbeille  ·  Échap : désélectionner  ·  Ctrl+R : actualiser  ·  Ctrl+B : menu latéral  ·  Ctrl+K : palette de commandes")),
                (icons::IMAGE, tr("Visionneuse : ← → naviguer  ·  F favori  ·  Espace diaporama  ·  F11 plein écran  ·  molette zoom")),
                (icons::ZOOM_IN, tr("Zoom : molette  ·  + et − par paliers  ·  0 ajuster  ·  1 taille réelle  ·  double-clic (visionneuse) : ajuster / taille réelle")),
                (icons::PEN, tr("Éditeur : Ctrl+Z annuler  ·  Ctrl+Y rétablir  ·  clic molette ou Espace + glisser : déplacer l'image")),
                (icons::PIN, tr("Capture épinglée : glisser pour déplacer  ·  bords, coins ou molette pour la taille  ·  Ctrl + molette : opacité  ·  double-clic : taille réelle  ·  + et − par paliers  ·  Ctrl+C : copier  ·  clic droit ou Échap pour fermer")),
                (icons::GIF, tr("Zone → GIF : choisis la zone, puis une barre affiche la durée. Tu peux mettre en pause, arrêter (ou refaire le raccourci) pour enregistrer le GIF, ou annuler avec ✕. Pour le couper, l'accélérer, le recadrer ou le redimensionner : « Modifier » dans la galerie")),
                (icons::MENU, tr("Icône du tray : clic gauche = galerie  ·  clic molette = capture  ·  clic droit = menu")),
            ] {
                row_info(ui, rows, icon, l);
            }
        });
        self.reset_row(ui, SetCat::Shortcuts);
    }

    pub(super) fn set_capture(&mut self, ui: &mut egui::Ui) {
        page_head(ui, icons::CAMERA, tr("Capture"), tr("Comment l'écran est capturé, et ce qui se passe juste après."));
        let c = &mut self.cfg;
        group(ui, tr("Source"), |ui, rows| {
            row(ui, rows, tr("Écran à capturer"), tr("L'écran utilisé par le raccourci de capture."), |ui| {
                segmented(
                    ui,
                    &mut c.monitor_mode,
                    &[("primary".to_string(), tr("Principal")), ("cursor".to_string(), tr("Sous la souris")), ("all".to_string(), tr("Tous les écrans"))],
                );
            });
            row(
                ui,
                rows,
                tr("Résolution de sortie"),
                tr("« Native » garde la résolution réelle de l'écran (vraie 4K sur un écran 4K). Choisir 4K sur un écran plus petit agrandit l'image, sans détail en plus."),
                |ui| {
                    let label = |w: u32| match w {
                        0 => tr("Native (celle de l'écran)"),
                        3840 => tr("4K · 3840 px de large"),
                        2560 => "1440p · 2560 px",
                        1920 => "1080p · 1920 px",
                        _ => "720p · 1280 px",
                    };
                    egui::ComboBox::new("res", "").width(220.0).selected_text(label(c.target_width)).show_ui(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        for w in [0u32, 3840, 2560, 1920, 1280] {
                            if menu_item(ui, icons::MONITOR, label(w), c.target_width == w, "").clicked() {
                                c.target_width = w;
                            }
                        }
                    });
                },
            );
            row(ui, rows, tr("Délai avant capture"), tr("Attend quelques secondes avant de capturer : pratique pour ouvrir un menu ou changer de fenêtre."), |ui| {
                stepper(ui, "delay", &mut c.delay_secs, 0..=60, 1, "s");
            });
            toggle_row(ui, rows, tr("Montrer la souris sur les captures"), tr("Le pointeur apparaît sur les captures de l'écran, de la fenêtre active et de la dernière zone. Jamais sur une zone que tu choisis à la souris."), &mut c.cursor);
            toggle_row(ui, rows, tr("Loupe pendant la sélection"), tr("Agrandit les pixels autour de la souris quand tu sélectionnes une zone, avec la position et la couleur. Les flèches du clavier déplacent la souris d'un pixel (Maj : 10)."), &mut c.loupe);
        });
        group(ui, tr("GIF animé"), |ui, rows| {
            row(ui, rows, tr("Images par seconde"), tr("Plus il y en a, plus c'est fluide, mais plus le fichier est lourd. Un enregistrement dure 60 secondes au maximum."), |ui| {
                segmented(ui, &mut c.gif_fps, &[(10, "10"), (15, "15"), (20, "20"), (25, "25")]);
            });
            toggle_row(ui, rows, tr("Montrer la souris"), tr("Le pointeur de la souris apparaît dans le GIF : pratique pour un tuto."), &mut c.gif_cursor);
            toggle_row(ui, rows, tr("Compte à rebours"), tr("3 secondes avant le début de l'enregistrement, le temps de se préparer."), &mut c.gif_countdown);
            toggle_row(ui, rows, tr("Estimer le poids automatiquement"), tr("Dans l'éditeur de GIF et la fenêtre « Exporter en GIF », le poids du résultat est recalculé après chaque changement. Désactivé : un bouton « Calculer » le fait à la demande, sans calcul en arrière-plan."), &mut c.gif_estimate);
        });
        group(ui, "Timelapse", |ui, rows| {
            row(ui, rows, tr("Intervalle"), tr("Une capture toutes les N secondes quand le timelapse est activé depuis le menu de l'icône du tray."), |ui| {
                stepper(ui, "interval", &mut c.interval_secs, 5..=3600, 1, "s");
            });
        });
        group(ui, tr("Après la capture"), |ui, rows| {
            toggle_row(ui, rows, tr("Copier dans le presse-papiers"), tr("L'image est prête à être collée (Ctrl+V) dans un message, un document…"), &mut c.clipboard);
            toggle_row(ui, rows, tr("Clignotement de l'icône"), tr("L'icône du tray devient verte un instant pour confirmer la capture."), &mut c.flash);
            toggle_row(ui, rows, tr("Bip sonore"), tr("Joue un petit son à chaque capture."), &mut c.sound);
            toggle_row(ui, rows, tr("Aperçu flottant"), tr("Une vignette de la capture s'affiche quelques secondes dans un coin de l'écran : Copier, Annoter, Épingler ou Supprimer."), &mut c.preview);
        });
        self.reset_row(ui, SetCat::Capture);
    }

    pub(super) fn set_files(&mut self, ui: &mut egui::Ui) {
        page_head(ui, icons::FOLDER, tr("Fichiers"), tr("Où et comment les captures sont enregistrées."));
        // rangement par type : ce qui reste dans le dossier principal
        let unsorted = if self.cfg.folder_per_kind { self.unsorted() } else { 0 };
        let mut sort_now = false;
        let c = &mut self.cfg;
        group(ui, tr("Enregistrement"), |ui, rows| {
            row_below(ui, rows, tr("Dossier des captures"), tr("Le dossier est créé automatiquement s'il n'existe pas."), |ui| {
                // le bouton d'abord (calé à droite), puis le champ prend toute la place qui reste
                ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if pill(ui, icons::FOLDER_OPEN, tr("Parcourir…")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().pick_folder() {
                            c.save_dir = p.display().to_string();
                        }
                    }
                    field(ui, &mut c.save_dir, "", ui.available_width());
                });
                });
                if let Some((name, free, total)) = disk_of(ui.ctx(), &c.save_dir) {
                    ui.add_space(10.0);
                    let left = trf("{0} libres sur {1}", &[&disk_size(free), &disk_size(total)]);
                    disk_bar(ui, &trf("Disque {0}", &[&name]), &left, 1.0 - free as f32 / total as f32, disk_low(free));
                }
            });
            row_below(ui, rows, tr("Nom des fichiers"), tr("Clique sur une variable pour l'ajouter au nom."), |ui| {
                field(ui, &mut c.name_template, "{app}_{date}", ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    for (var, what) in [
                        ("{window}", tr("fenêtre")),
                        ("{app}", tr("programme")),
                        ("{date}", tr("date")),
                        ("{time}", tr("heure")),
                        ("{year}", tr("année")),
                        ("{month}", tr("mois")),
                        ("{day}", tr("jour")),
                        ("{res}", tr("résolution")),
                        ("{n}", tr("numéro")),
                    ] {
                        let acc = accent_of(ui.visuals());
                        let mut job = egui::text::LayoutJob::default();
                        let f = FontId::monospace(12.5);
                        job.append(var, 0.0, egui::TextFormat { font_id: f, color: acc.lerp_to_gamma(ui.visuals().text_color(), 0.3), ..Default::default() });
                        job.append(what, 6.0, egui::TextFormat { font_id: FontId::proportional(12.5), color: ui.visuals().weak_text_color(), ..Default::default() });
                        if ui.add(egui::Button::new(job).rounding(15.0).min_size(vec2(0.0, 30.0)).stroke(Stroke::NONE)).clicked() {
                            let t = &mut c.name_template;
                            if !t.is_empty() && !t.ends_with(['_', '-', ' ']) {
                                t.push('_');
                            }
                            t.push_str(var);
                        }
                    }
                });
                // aperçu du nom avec des valeurs d'exemple
                let now = chrono::Local::now();
                let ext = if c.format == "jpg" { "jpg" } else { "png" };
                let name = c
                    .name_template
                    .replace("{window}", "Document")
                    .replace("{app}", "app")
                    .replace("{date}", &now.format("%Y-%m-%d").to_string())
                    .replace("{time}", &now.format("%Hh%Mm%Ss").to_string())
                    .replace("{year}", &now.format("%Y").to_string())
                    .replace("{month}", &now.format("%m").to_string())
                    .replace("{day}", &now.format("%d").to_string())
                    .replace("{res}", "2560x1440")
                    .replace("{n}", "0001");
                let name = if name.trim().is_empty() { "capture".to_string() } else { name };
                ui.horizontal_wrapped(|ui| {
                    let weak = ui.visuals().weak_text_color();
                    ui.label(egui::RichText::new(icons::IMAGE).color(weak));
                    ui.label(egui::RichText::new(tr("Aperçu :")).size(13.0).color(weak));
                    ui.label(egui::RichText::new(format!("{name}.{ext}")).monospace().size(12.5));
                });
            });
            row(ui, rows, tr("Format"), tr("PNG garde une qualité parfaite ; JPEG est plus léger."), |ui| {
                segmented(ui, &mut c.format, &[("png".to_string(), "PNG"), ("jpg".to_string(), "JPEG")]);
            });
            if c.format == "jpg" {
                row(ui, rows, tr("Qualité JPEG"), tr("Plus elle est élevée, plus l'image est fidèle, mais plus le fichier est lourd."), |ui| {
                    slider(ui, &mut c.jpg_quality, 50..=100, "");
                });
            } else {
                row(ui, rows, tr("Compression PNG"), tr("Maximale : fichiers plus petits, enregistrement un peu plus lent. La qualité reste parfaite."), |ui| {
                    segmented(ui, &mut c.png_level, &[(0u8, tr("Rapide")), (1u8, tr("Normale")), (2u8, tr("Maximale"))]);
                });
            }
            toggle_row(ui, rows, tr("Un dossier par type"), tr("Les captures, les GIF, les vidéos et les clips vont chacun dans leur dossier : Captures, GIF, Videos et Clips."), &mut c.folder_per_kind);
            if unsorted > 0 {
                row(ui, rows, tr("Fichiers pas encore rangés"), &trf("{0} fichier(s) dans le dossier principal. Les sous-dossiers existants ne sont pas touchés.", &[&unsorted]), |ui| {
                    sort_now = pill(ui, icons::FOLDER_TREE, tr("Ranger")).clicked();
                });
            }
            // sous-dossiers : un seul rangement à la fois (la galerie lit un niveau de sous-dossiers, dans le
            // dossier principal et dans ceux de type)
            row(ui, rows, tr("Sous-dossiers"), tr("Range chaque capture dans un dossier au nom de la fenêtre active, ou du mois (« 2026-12 »)."), |ui| {
                let mut mode = if c.folder_per_window { 1u8 } else if c.folder_per_month { 2 } else { 0 };
                if segmented(ui, &mut mode, &[(0u8, tr("Aucun")), (1u8, tr("Par fenêtre")), (2u8, tr("Par mois"))]) {
                    c.folder_per_window = mode == 1;
                    c.folder_per_month = mode == 2;
                }
            });
        });
        group(ui, tr("Nettoyage automatique"), |ui, rows| {
            row(
                ui,
                rows,
                tr("Supprimer les anciens éléments"),
                tr("Met à la corbeille les captures, GIF, vidéos et clips plus anciens que ce délai. 0 = désactivé. Les favoris sont toujours conservés, et la corbeille Windows permet de tout récupérer."),
                |ui| {
                    stepper(ui, "cleanup", &mut c.cleanup_days, 0..=9999, 1, tr(" jours").trim());
                },
            );
        });
        group(ui, tr("Éditeur externe"), |ui, rows| {
            row_below(ui, rows, tr("Programme d'édition"), tr("Utilisé par le bouton « Modifier dans l'éditeur externe » (Paint par défaut)."), |ui| {
                ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if pill(ui, icons::FOLDER_OPEN, tr("Parcourir…")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("exe", &["exe"]).pick_file() {
                            c.editor = p.display().to_string();
                        }
                    }
                    field(ui, &mut c.editor, "mspaint", ui.available_width());
                });
                });
            });
        });
        if sort_now {
            self.sort_files();
        }
        self.reset_row(ui, SetCat::Files);
    }

    pub(super) fn set_look(&mut self, ui: &mut egui::Ui) {
        page_head(ui, icons::PALETTE, tr("Apparence"), tr("Le thème et la couleur de l'interface. Les changements sont visibles tout de suite."));
        // les cartes de thème puis les pastilles d'accent apparaissent en cascade à l'arrivée sur la page
        let since = crate::motion::since(self.tab_at).min(crate::motion::since(self.cat_at));
        let appear = |n: usize| ease_out(((since - 0.1 - n as f32 * 0.035) / 0.45).clamp(0.0, 1.0));
        if appear(THEMES.len() + ACCENTS.len() + 1) < 1.0 {
            ui.ctx().request_repaint();
        }
        let c = &mut self.cfg;
        group(ui, tr("Thème"), |ui, rows| {
            row_below(ui, rows, tr("Thème"), tr("Choisis l'ambiance de l'interface : le changement est immédiat."), |ui| {
                let fixed = c.accent;
                let auto = c.accent_auto;
                ui.horizontal_wrapped(|ui| {
                    for (n, (key, name)) in THEMES.iter().enumerate() {
                        let pal = palette(key);
                        // en mode « Auto », chaque vignette montre la couleur d'accent de son propre thème
                        let a = if auto { theme_accent(key) } else { fixed };
                        if theme_card(ui, c.theme == *key, tr(name), &pal, col(a[0], a[1], a[2]), appear(n)).clicked() {
                            c.theme = key.to_string();
                        }
                    }
                });
            });
            row_below(ui, rows, tr("Couleur d'accent"), tr("Boutons principaux, sélection, barres et liseré du menu. Choisis une couleur proposée ou la tienne. « Auto » suit la couleur de chaque thème."), |ui| {
                ui.horizontal_wrapped(|ui| {
                    let ctx = ui.ctx().clone();
                    let now = ctx.input(|i| i.time);
                    let rip_id = egui::Id::new("accent_ripple");
                    let ripple = ctx.data(|d| d.get_temp::<(usize, f64)>(rip_id));
                    // bouton « Auto » : la couleur suit le thème. Pastille aux couleurs du thème actuel + libellé,
                    // dans une capsule pour le distinguer des couleurs fixes
                    {
                        let ta = theme_accent(&c.theme);
                        let tcol = col(ta[0], ta[1], ta[2]);
                        let (r, resp) = ui.allocate_exact_size(vec2(84.0, 28.0), Sense::click());
                        let resp = resp.on_hover_text(tr("Couleur du thème : l'accent suit le thème choisi"));
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        let on = c.accent_auto;
                        let hk = ctx.animate_bool_with_time_and_easing(resp.id.with("hov"), resp.hovered(), crate::motion::t(anim::HOVER), egui::emath::easing::cubic_out);
                        let sk = ctx.animate_bool_with_time_and_easing(resp.id.with("sel"), on, crate::motion::t(0.4), egui::emath::easing::back_out);
                        let k = appear(THEMES.len());
                        let mut p = ui.painter().clone();
                        p.multiply_opacity(k);
                        let r = r.translate(vec2(0.0, 10.0 * (1.0 - k))).expand(1.5 * hk);
                        let v = ui.visuals();
                        let txt = v.text_color();
                        p.rect_filled(r, 14.0, v.widgets.inactive.bg_fill.lerp_to_gamma(v.widgets.hovered.bg_fill, hk));
                        p.rect_stroke(r, 14.0, Stroke::new(1.0 + 1.0 * sk.clamp(0.0, 1.0), v.widgets.inactive.bg_stroke.color.lerp_to_gamma(tcol, sk.clamp(0.0, 1.0))));
                        // pastille en dégradé circulaire de quelques couleurs de thèmes, centre = couleur du thème actuel
                        let cc = pos2(r.min.x + 15.0, r.center().y);
                        let spin = if resp.hovered() && !crate::motion::off() { ctx.input(|i| i.time) as f32 * 1.2 } else { 0.0 }; // tourne au survol
                        let segs = [theme_accent("ocean"), theme_accent("neon"), theme_accent("ruby"), theme_accent("mocha"), theme_accent("forest"), theme_accent("midnight")];
                        for (j, sc) in segs.iter().enumerate() {
                            let a0 = j as f32 / segs.len() as f32 * std::f32::consts::TAU;
                            let a1 = (j + 1) as f32 / segs.len() as f32 * std::f32::consts::TAU;
                            let pts: Vec<Pos2> = std::iter::once(cc)
                                .chain((0..=6).map(|t| {
                                    let a = a0 + (a1 - a0) * t as f32 / 6.0 + spin;
                                    cc + vec2(a.cos(), a.sin()) * 9.0
                                }))
                                .collect();
                            p.add(egui::Shape::convex_polygon(pts, col(sc[0], sc[1], sc[2]), Stroke::NONE));
                        }
                        p.circle_filled(cc, 5.0, tcol);
                        p.circle_stroke(cc, 5.0, Stroke::new(1.5_f32, v.widgets.inactive.bg_fill));
                        p.text(pos2(cc.x + 14.0, r.center().y), Align2::LEFT_CENTER, tr("Auto|accent"), FontId::new(14.0, egui::FontFamily::Name("bold".into())), txt);
                        if resp.hovered() {
                            ctx.request_repaint();
                        }
                        if let Some((rn, t0)) = ripple {
                            let e = ((now - t0) as f32 / 0.6).clamp(0.0, 1.0);
                            if rn == usize::MAX && e < 1.0 {
                                p.rect_stroke(r.expand(10.0 * ease_out(e)), 14.0 + 10.0 * e, Stroke::new(2.5 * (1.0 - e), tcol));
                                ctx.request_repaint();
                            }
                        }
                        if resp.clicked() {
                            c.accent_auto = true;
                            if !crate::motion::off() {
                                ctx.data_mut(|d| d.insert_temp(rip_id, (usize::MAX, now)));
                            }
                        }
                        ui.add_space(10.0);
                    }
                    for (n, a) in ACCENTS.iter().enumerate() {
                        let (r, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        let chosen = !c.accent_auto && c.accent == *a;
                        // survol : la pastille grossit ; choix : l'anneau se referme autour en rebondissant
                        let hk = ctx.animate_bool_with_time_and_easing(resp.id.with("hov"), resp.hovered(), crate::motion::t(anim::HOVER), egui::emath::easing::back_out);
                        let sk = ctx.animate_bool_with_time_and_easing(resp.id.with("sel"), chosen, crate::motion::t(0.4), egui::emath::easing::back_out);
                        let k = appear(THEMES.len() + 1 + n);
                        let ring = ui.visuals().text_color();
                        let color = col(a[0], a[1], a[2]);
                        let mut p = ui.painter().clone();
                        p.multiply_opacity(k);
                        let center = r.center() + vec2(0.0, 10.0 * (1.0 - k));
                        p.circle_filled(center, (10.0 + 2.0 * hk) * (0.4 + 0.6 * k), color);
                        if sk > 0.01 {
                            p.circle_stroke(center, 10.0 + 3.5 * sk, Stroke::new(2.0 * sk.min(1.0), ring));
                        } else if hk > 0.01 {
                            p.circle_stroke(center, 12.5, Stroke::new(1.2_f32, ring.gamma_multiply(hk.min(1.0))));
                        }
                        // onde de la couleur choisie
                        if let Some((rn, t0)) = ripple {
                            let e = ((now - t0) as f32 / 0.6).clamp(0.0, 1.0);
                            if rn == n && e < 1.0 {
                                p.circle_stroke(center, 13.0 + 16.0 * ease_out(e), Stroke::new(2.5 * (1.0 - e), color));
                                ctx.request_repaint();
                            }
                        }
                        if resp.clicked() {
                            c.accent = *a;
                            c.accent_auto = false;
                            if !crate::motion::off() {
                                ctx.data_mut(|d| d.insert_temp(rip_id, (n, now)));
                            }
                        }
                    }
                    ui.add_space(8.0);
                    // couleur libre : elle montre la couleur affichée ; la modifier repasse en couleur fixe
                    // (dans la cascade, après les pastilles ; entourée quand c'est elle qui est choisie)
                    let mut free = c.accent_rgb();
                    let chosen = !c.accent_auto && !ACCENTS.contains(&c.accent);
                    crate::picker::color_button_anim(ui, "accent", &mut free, appear(THEMES.len() + 1 + ACCENTS.len()), chosen);
                    if free != c.accent_rgb() {
                        c.accent = free;
                        c.accent_auto = false;
                    }
                });
            });
        });
        group(ui, tr("Animations"), |ui, rows| {
            toggle_row(
                ui,
                rows,
                tr("Désactiver les animations"),
                tr("Tout apparaît et change d'un coup, partout : pages, miniatures, thèmes, menus, notifications, logo de la page « Galerie ». Un peu moins de travail pour le processeur et la carte graphique."),
                &mut c.no_anim,
            );
        });
        group(ui, tr("Visionneuse"), |ui, rows| {
            row(
                ui,
                rows,
                tr("Durée de chaque image du diaporama"),
                tr("Temps d'affichage d'une capture avant de passer à la suivante (Espace lance le diaporama dans la visionneuse). L'ordre se choisit dans le menu « Plus… » de la visionneuse."),
                |ui| {
                    stepper(ui, "slide", &mut c.slide_secs, 1..=60, 1, "s");
                },
            );
            toggle_row(ui, rows, tr("Laisser les GIF aller jusqu'au bout"), tr("Dans le diaporama, un GIF reste affiché jusqu'à la fin de son animation, même s'il dure plus longtemps."), &mut c.slide_gif_full);
        });
        group(ui, tr("Galerie"), |ui, rows| {
            row(
                ui,
                rows,
                tr("Page « Galerie »"),
                tr("Ce qui s'affiche quand tu cliques sur « Galerie » dans le menu : le logo de Shirokap, animé en douceur ou fixe, et un bouton pour chaque onglet. L'animation s'arrête quand la fenêtre n'est pas au premier plan."),
                |ui| {
                    segmented(ui, &mut c.gallery_home, &[("still".to_string(), tr("Logo fixe")), ("breathe".to_string(), tr("Logo animé"))]);
                },
            );
            toggle_row(
                ui,
                rows,
                tr("Commandes récentes dans la palette"),
                tr("La palette de commandes (Ctrl+K) affiche d'abord les dernières commandes utilisées. Désactivé : elles ne sont plus affichées ni retenues, et la liste est effacée quand tu enregistres."),
                &mut c.palette_recent,
            );
        });
        group(ui, tr("Menu de l'icône du tray"), |ui, rows| {
            row(
                ui,
                rows,
                tr("Style du menu"),
                tr("Moderne : menu dessiné aux couleurs de l'appli (police Inter, coins arrondis), qui s'ouvre en une fraction de seconde. Système : menu natif de Windows, instantané."),
                |ui| {
                    segmented(ui, &mut c.tray_menu, &[("modern".to_string(), tr("Moderne")), ("native".to_string(), tr("Système"))]);
                },
            );
        });
        self.reset_row(ui, SetCat::Look);
    }

    pub(super) fn set_privacy(&mut self, ui: &mut egui::Ui) {
        page_head(ui, icons::SHIELD, tr("Confidentialité"), tr("Évite de capturer ou de filmer des fenêtres sensibles par accident."));
        let c = &mut self.cfg;
        group(ui, tr("Fenêtres à ne jamais capturer"), |ui, rows| {
            row_below(
                ui,
                rows,
                tr("Mots à surveiller"),
                tr("Pour les captures d'écran, la copie de texte, le timelapse et les GIF. Si le titre de la fenêtre active contient l'un de ces mots (séparés par des virgules), la capture est ignorée ; pendant un GIF, l'image reste figée tant que cette fenêtre est active."),
                |ui| {
                    ui.push_id("words", |ui| field(ui, &mut c.blocklist, tr("ex : keepass, bitwarden, banque"), ui.available_width()));
                },
            );
        });
        group(ui, tr("Fenêtres à ne jamais enregistrer/clipper"), |ui, rows| {
            row_below(
                ui,
                rows,
                tr("Mots à surveiller dans les vidéos"),
                tr("Pour les enregistrements et les clips. Tant que le titre de la fenêtre active contient l'un de ces mots (séparés par des virgules), l'image de la vidéo est noire ; elle revient dès que tu changes de fenêtre. Le replay buffer cache aussi cette fenêtre : un clip gardé plus tard ne la montre pas."),
                |ui| {
                    ui.push_id("words-video", |ui| field(ui, &mut c.blocklist_video, tr("ex : keepass, bitwarden, banque"), ui.available_width()));
                },
            );
            toggle_row(ui, rows, tr("Couper aussi le son"), tr("Le son du PC et le micro sont muets pendant que l'image est cachée."), &mut c.blocklist_mute);
        });
        self.reset_row(ui, SetCat::Privacy);
    }

    pub(super) fn set_system(&mut self, ui: &mut egui::Ui) {
        page_head(ui, icons::SYSTEM, tr("Système"), tr("Démarrage, sauvegarde des réglages et informations."));
        group(ui, tr("Langue"), |ui, rows| {
            row(
                ui,
                rows,
                tr("Langue de l'interface"),
                tr("« Automatique » suit la langue de Windows (anglais si elle n'est pas disponible). Le changement est visible tout de suite."),
                |ui| {
                    let name = lang_label;
                    egui::ComboBox::new("lang", "").width(260.0).selected_text(name(&self.cfg.language)).show_ui(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        for (code, _, _) in LANGUAGES {
                            if menu_item(ui, "", &name(code), self.cfg.language == code, "").clicked() {
                                self.cfg.language = code.to_string();
                            }
                        }
                    });
                },
            );
        });
        // fin d'une activation / désactivation du démarrage en administrateur (après la confirmation de Windows)
        if let Some((target, rx)) = &self.admin_job {
            if let Ok(r) = rx.try_recv() {
                let target = *target;
                self.admin_job = None;
                self.admin_start = admin_task_exists();
                self.admin_other = if self.admin_start { admin_task_other() } else { None };
                self.autostart = autostart_enabled();
                self.status = match r {
                    Ok(()) if target => ic(icons::CHECK, tr("Démarrage en tant qu'administrateur activé")),
                    Ok(()) => ic(icons::CHECK, tr("Démarrage en tant qu'administrateur désactivé")),
                    Err(e) => {
                        log(&format!("administrator start: {e}"));
                        ic(icons::ALERT, tr("Annulé : Windows n'a pas confirmé le changement"))
                    }
                };
            } else {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            }
        }
        group(ui, tr("Démarrage"), |ui, rows| {
            if toggle_row(ui, rows, tr("Lancer avec Windows"), tr("Shirokap démarre en silence dans la zone de notification à l'ouverture de session."), &mut self.autostart) {
                if !self.autostart && self.admin_start {
                    // retirer la tâche « en administrateur » demande une confirmation de Windows
                    let (tx, rx) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        set_autostart(false);
                        let _ = tx.send(if admin_task_exists() { Err("task still there".to_string()) } else { Ok(()) });
                    });
                    self.admin_job = Some((false, rx));
                    self.status = ic(icons::SHIELD, tr("Confirme le changement dans la fenêtre de Windows…"));
                } else {
                    set_autostart(self.autostart);
                }
            }
            if self.autostart {
                let mut admin = self.admin_start;
                let busy = self.admin_job.is_some();
                let desc = tr("Les raccourcis marchent aussi dans les applications lancées en tant qu'administrateur (Gestionnaire des tâches, certains jeux). Windows demande une confirmation quand tu actives l'option, mais pas à chaque démarrage. Active-la seulement si tu en as besoin.");
                let changed = ui.add_enabled_ui(!busy, |ui| toggle_row(ui, rows, tr("En tant qu'administrateur"), desc, &mut admin)).inner;
                if changed && !busy {
                    let (tx, rx) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        let _ = tx.send(set_admin_start(admin));
                    });
                    self.admin_job = Some((admin, rx));
                    self.status = ic(icons::SHIELD, tr("Confirme le changement dans la fenêtre de Windows…"));
                }
                if let (Some(other), false) = (self.admin_other.clone(), busy) {
                    // version portable déplacée, ou nouvelle version téléchargée ailleurs
                    let desc = trf("Elle lance encore {0} : mets-la à jour pour qu'elle lance celui-ci.", &[&other]);
                    row(ui, rows, tr("La tâche lance un autre Shirokap"), &desc, |ui| {
                        if pill(ui, icons::SHIELD, tr("Mettre à jour")).clicked() {
                            let (tx, rx) = std::sync::mpsc::channel();
                            std::thread::spawn(move || {
                                let _ = tx.send(set_admin_start(true));
                            });
                            self.admin_job = Some((true, rx));
                            self.status = ic(icons::SHIELD, tr("Confirme le changement dans la fenêtre de Windows…"));
                        }
                    });
                } else if self.elevated {
                    row(ui, rows, tr("Shirokap tourne en tant qu'administrateur"), tr("Les raccourcis fonctionnent dans toutes les applications."), |_| {});
                } else if self.admin_start && !busy {
                    row(ui, rows, tr("Shirokap ne tourne pas encore en tant qu'administrateur"), tr("L'option s'applique au prochain démarrage de Windows, ou tout de suite en redémarrant Shirokap."), |ui| {
                        if pill(ui, icons::SHIELD, tr("Redémarrer en tant qu'administrateur")).clicked() {
                            send_to_daemon("restart_admin");
                            self.status = ic(icons::SHIELD, tr("Shirokap redémarre en tant qu'administrateur…"));
                        }
                    });
                }
            }
            toggle_row(ui, rows, tr("Ouvrir la fenêtre au lancement"), tr("Quand tu lances Shirokap toi-même (recherche Windows, raccourci, exe), sa fenêtre s'ouvre en plus de l'icône du tray. Au démarrage de Windows, il reste discret."), &mut self.cfg.open_at_launch);
        });
        group(ui, tr("Configuration"), |ui, rows| {
            row_below(ui, rows, tr("Sauvegarder ou transférer tes réglages"), tr("Exporte tes réglages dans un fichier, ou importe-les sur un autre PC."), |ui| {
                ui.horizontal_wrapped(|ui| {
                    if pill(ui, icons::EXPORT, tr("Exporter…")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().set_file_name("shirokap-config.toml").save_file() {
                            let _ = std::fs::write(p, toml::to_string_pretty(&self.cfg).unwrap_or_default());
                        }
                    }
                    if pill(ui, icons::FOLDER_OPEN, tr("Importer…")).clicked() {
                        self.import_config();
                    }
                    if ghost(ui, icons::FOLDER_COG, tr("Ouvrir le dossier de configuration")).clicked() {
                        if let Some(d) = config_path().parent() {
                            let _ = Command::new("explorer").arg(d).spawn();
                        }
                    }
                });
            });
        });
        group(ui, tr("Dépannage"), |ui, rows| {
            row_below(
                ui,
                rows,
                tr("Journal"),
                tr("En cas de problème (plantage, capture qui échoue, raccourci indisponible), le journal contient les détails. Joins-le quand tu signales un bug."),
                |ui| {
                    let has = log_size() > 0;
                    let clear_label = if has { format!("{} ({})", tr("Vider le journal"), human(log_size())) } else { tr("Vider le journal").to_string() };
                    let act = log_actions(
                        ui,
                        tr("Ouvrir le journal"),
                        &clear_label,
                        has,
                        tr("Efface le journal. Il ne grossit pas à l'infini : au-delà de 512 Ko, il repart de zéro en gardant une seule ancienne version."),
                        tr("Garde une copie datée du journal actuel (shirokap-backup-date.log) dans le même dossier, puis repart d'un journal vide. Pratique pour garder les lignes d'un bug précis et les joindre à un signalement. Une seule sauvegarde est gardée : la précédente est remplacée. Ton nom d'utilisateur Windows y est masqué."),
                    );
                    match act {
                        Some(0) => {
                            // journal absent (vidé ou sauvegardé) : on le crée vide, sinon le Bloc-notes demande
                            let _ = std::fs::create_dir_all(log_dir());
                            let _ = std::fs::OpenOptions::new().create(true).append(true).open(log_path());
                            let _ = Command::new("notepad").arg(log_path()).spawn();
                        }
                        Some(1) => {
                            let _ = std::fs::create_dir_all(log_dir());
                            let _ = Command::new("explorer").arg(log_dir()).spawn();
                        }
                        Some(2) => {
                            if let Some(name) = backup_log() {
                                self.status = ic(icons::CHECK, &trf("Journal sauvegardé dans « {0} »", &[&name]));
                            }
                        }
                        Some(3) => self.confirm_log = true,
                        _ => {}
                    }
                },
            );
            row(ui, rows, tr("Signaler un bug"), tr("Ouvre le formulaire de GitHub dans ton navigateur (il faut un compte). Joins-y une sauvegarde du journal."), |ui| {
                if pill(ui, icons::EXTERNAL, tr("Signaler un bug")).clicked() {
                    let _ = Command::new("explorer").arg(format!("{REPO_URL}/issues/new/choose")).spawn();
                }
            });
        });
        group(ui, tr("À propos"), |ui, rows| {
            let title = format!("Shirokap {}", env!("CARGO_PKG_VERSION"));
            row(ui, rows, &title, tr("© 2026 Saishiiro, auteur original · logiciel libre sous licence GPL-3.0 (avec les conditions de NOTICE.md), fourni sans aucune garantie."), |ui| {
                if pill(ui, icons::SPARKLES, tr("Revoir l'écran d'accueil")).clicked() {
                    self.show_welcome = true;
                }
            });
            row(ui, rows, tr("Nouvelles versions"), tr("Shirokap ne cherche jamais de mise à jour tout seul. La page des versions s'ouvre dans ton navigateur."), |ui| {
                if pill(ui, icons::EXTERNAL, tr("Voir les versions")).clicked() {
                    let _ = Command::new("explorer").arg(format!("{REPO_URL}/releases")).spawn();
                }
            });
            row(ui, rows, tr("Code source"), REPO_URL.trim_start_matches("https://"), |ui| {
                if pill(ui, icons::EXTERNAL, tr("Ouvrir sur GitHub")).clicked() {
                    let _ = Command::new("explorer").arg(REPO_URL).spawn();
                }
            });
            row(
                ui,
                rows,
                tr("Licences"),
                tr("Police Inter © Rasmus Andersson (SIL Open Font License 1.1) · icônes Lucide © Lucide Icons and Contributors (licence ISC) · moteur vidéo OBS Studio © OBS Project (GPL-2.0 ou ultérieure)."),
                |ui| {
                    if pill(ui, icons::LICENSE, tr("Voir les licences")).clicked() {
                        self.show_licenses = true;
                    }
                },
            );
        });
        group(ui, tr("Désinstallation"), |ui, rows| {
            row(ui, rows, tr("Désinstaller Shirokap"), tr("Ouvre une fenêtre où tu choisis ce que tu supprimes. Rien n'est supprimé avant ta confirmation."), |ui| {
                if tinted_pill(ui, icons::TRASH, tr("Désinstaller…"), danger(ui)).clicked() {
                    self.confirm_uninstall = true;
                }
            });
        });
        self.reset_row(ui, SetCat::System);
    }

    /// Fenêtre « Licences » : le texte complet de la licence de Shirokap (GPL-3.0) et de celles de la
    /// police Inter et des icônes Lucide, intégrés à l'exe (la version portable n'a pas d'autres fichiers).
    pub(super) fn licenses_ui(&mut self, ctx: &egui::Context) {
        let k = ctx.animate_bool_with_time_and_easing(egui::Id::new("licenses_k"), self.show_licenses, crate::motion::t(0.25), egui::emath::easing::cubic_out);
        if k < 0.01 {
            return;
        }
        let screen = ctx.screen_rect();
        let mut close = false;
        egui::Area::new(egui::Id::new("licenses_dim")).order(egui::Order::Middle).fixed_pos(screen.min).show(ctx, |ui| {
            let (_, r) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha((120.0 * k) as u8));
            if r.clicked() {
                close = true;
            }
        });
        let w = 720.0_f32.min(screen.width() - 60.0);
        let h = 640.0_f32.min(screen.height() - 80.0);
        egui::Area::new(egui::Id::new("licenses_card"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 14.0 * (1.0 - k)))
            .interactable(self.show_licenses)
            .show(ctx, |ui| {
                ui.multiply_opacity(k);
                let dark = ui.visuals().dark_mode;
                egui::Frame::none()
                    .fill(ui.visuals().window_fill)
                    .rounding(20.0)
                    .stroke(Stroke::new(1.0_f32, ui.visuals().widgets.noninteractive.bg_stroke.color))
                    .shadow(egui::epaint::Shadow { offset: vec2(0.0, 14.0), blur: 44.0, spread: 0.0, color: Color32::from_black_alpha(if dark { 160 } else { 60 }) })
                    .inner_margin(egui::Margin::same(22.0))
                    .show(ui, |ui| {
                        ui.set_width(w - 44.0);
                        ui.set_height(h - 44.0);
                        ui.horizontal(|ui| {
                            ui.label(bold_text(&ic(icons::LICENSE, tr("Licences")), 18.0));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ghost(ui, icons::CLOSE, tr("Fermer")).clicked() {
                                    close = true;
                                }
                            });
                        });
                        ui.add_space(8.0);
                        // la licence d'OBS est posée avec le moteur vidéo : son onglet n'apparaît qu'avec lui
                        let obs = obs_license();
                        let mut tabs = vec![(0, "Shirokap · GPL-3.0"), (3, "Shirokap · NOTICE"), (1, "Inter · OFL 1.1"), (2, "Lucide · ISC")];
                        if obs.is_some() {
                            tabs.push((4, "OBS · GPL-2.0"));
                        } else if self.license_tab == 4 {
                            self.license_tab = 0;
                        }
                        segmented(ui, &mut self.license_tab, &tabs);
                        ui.add_space(4.0);
                        let sub = match self.license_tab {
                            3 => tr("Conditions supplémentaires de Shirokap, en anglais puis en français."),
                            4 => tr("Moteur vidéo OBS Studio © OBS Project, téléchargé depuis ses versions officielles. Texte officiel, en anglais."),
                            _ => tr("Textes officiels, en anglais."),
                        };
                        ui.label(egui::RichText::new(sub).size(12.5).color(ui.visuals().weak_text_color()));
                        ui.add_space(6.0);
                        let text: std::borrow::Cow<str> = match self.license_tab {
                            1 => include_str!("../../assets/fonts/LICENSE-Inter.txt").into(),
                            2 => include_str!("../../assets/fonts/LICENSE-Lucide.txt").into(),
                            3 => notice_text().into(),
                            4 => obs.unwrap_or_default().into(),
                            _ => include_str!("../../LICENSE").into(),
                        };
                        egui::Frame::none().fill(ui.visuals().extreme_bg_color).rounding(12.0).inner_margin(egui::Margin::same(14.0)).show(ui, |ui| {
                            egui::ScrollArea::vertical().id_salt(("licenses_text", self.license_tab)).auto_shrink([false, false]).show(ui, |ui| {
                                ui.label(egui::RichText::new(text.as_ref()).monospace().size(12.5));
                            });
                        });
                    });
            });
        if self.show_licenses && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            close = true;
        }
        if close {
            self.show_licenses = false;
        }
    }
}

/// Dépôt du code source.
pub(super) const REPO_URL: &str = "https://github.com/Saishiiro/Shirokap";

/// Licence d'OBS (GPL-2.0), lue une fois dans le moteur vidéo installé (rien sans lui).
fn obs_license() -> Option<&'static str> {
    static TEXT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    if let Some(t) = TEXT.get() {
        return Some(t.as_str());
    }
    let t = std::fs::read_to_string(crate::obsrt::license_file()).ok()?;
    Some(TEXT.get_or_init(|| t).as_str())
}

/// NOTICE.md lisible dans l'appli : sans la mise en forme Markdown (titres, gras, code) ni le lien
/// « English · Français » qui ne sert que sur GitHub.
fn notice_text() -> String {
    let mut out = String::new();
    for line in include_str!("../../NOTICE.md").lines() {
        let l = line.trim_end();
        if l.starts_with("[English](") || l == "---" {
            continue;
        }
        let l = l.trim_start_matches('#').trim_start();
        out.push_str(&l.replace("**", "").replace('`', ""));
        out.push('\n');
    }
    // pas plus d'une ligne vide d'affilée
    while out.contains("\n\n\n") {
        out = out.replace("\n\n\n", "\n\n");
    }
    out.trim().to_string()
}

/// Les boutons d'un journal (celui de Shirokap, celui d'OBS) : à gauche ouvrir et le dossier ; tout à
/// droite vider (en rouge quand il y a de quoi), et juste avant sauvegarder, grisés quand il est vide.
/// Fenêtre étroite : sauvegarder et vider passent à la ligne, toujours à droite. Renvoie le bouton
/// cliqué : 0 ouvrir, 1 dossier, 2 sauvegarder, 3 vider.
pub(super) fn log_actions(ui: &mut egui::Ui, open: &str, clear_label: &str, has: bool, clear_tip: &str, save_tip: &str) -> Option<u8> {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let pad = 2.0 * ui.spacing().button_padding.x + ui.spacing().item_spacing.x;
    let w = |icon: &str, l: &str| ui.painter().layout_no_wrap(ic(icon, l), font.clone(), Color32::WHITE).size().x + pad;
    let need = w(icons::BUG, open) + w(icons::FOLDER_OPEN, tr("Ouvrir le dossier des journaux")) + w(icons::SAVE, tr("Sauvegarder le journal")) + w(icons::ERASER, clear_label) + 24.0;
    let mut act = None;
    let left = |ui: &mut egui::Ui, act: &mut Option<u8>| {
        if pill(ui, icons::BUG, open).clicked() {
            *act = Some(0);
        }
        if ghost(ui, icons::FOLDER_OPEN, tr("Ouvrir le dossier des journaux")).clicked() {
            *act = Some(1);
        }
    };
    // de droite à gauche : vider, puis sauvegarder
    let right = |ui: &mut egui::Ui, act: &mut Option<u8>| {
        if has {
            if tinted_pill(ui, icons::ERASER, clear_label, danger(ui)).on_hover_text(clear_tip).clicked() {
                *act = Some(3);
            }
            if pill(ui, icons::SAVE, tr("Sauvegarder le journal")).on_hover_text(save_tip).clicked() {
                *act = Some(2);
            }
        } else {
            ui.add_enabled_ui(false, |ui| ghost(ui, icons::ERASER, clear_label)).response.on_disabled_hover_text(clear_tip);
            ui.add_enabled_ui(false, |ui| pill(ui, icons::SAVE, tr("Sauvegarder le journal"))).response.on_disabled_hover_text(save_tip);
        }
    };
    if need <= ui.available_width() {
        ui.horizontal(|ui| {
            left(ui, &mut act);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| right(ui, &mut act));
        });
    } else {
        ui.horizontal_wrapped(|ui| left(ui, &mut act));
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 36.0), egui::Layout::right_to_left(egui::Align::Center), |ui| right(ui, &mut act));
    }
    act
}

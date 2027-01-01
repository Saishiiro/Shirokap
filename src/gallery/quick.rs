// Page « Réglages rapides » des paramètres (celle qui s'ouvre d'abord) : les réglages qu'on change le
// plus souvent, en tuiles à cliquer (comme ceux de Windows), puis une carte par rubrique, comme les
// boutons de la page « Galerie ». Comme ailleurs, rien n'est appliqué avant « Enregistrer ».
use super::*;

/// Largeur minimale et hauteur d'une tuile, écart entre deux.
const MIN_W: f32 = 200.0;
const TILE_H: f32 = 64.0;
const GAP: f32 = 10.0;

/// Ce que fait une tuile.
enum Kind {
    /// réglage activé ou non
    Toggle(bool),
    /// une valeur parmi plusieurs (une liste s'ouvre sous la tuile)
    Menu,
    /// ouvre une rubrique
    Link,
}

/// Nombre de colonnes de cases d'au moins `min_w` de large qui tiennent sur la largeur.
fn columns(ui: &egui::Ui, min_w: f32) -> usize {
    (((ui.available_width() + GAP) / (min_w + GAP)).floor() as usize).max(1)
}

/// Rectangles de `n` cases de `h` de haut, sur `cols` colonnes qui prennent toute la largeur.
fn grid_rects(ui: &mut egui::Ui, n: usize, cols: usize, h: f32) -> Vec<Rect> {
    let w = ui.available_width();
    let cw = (w - GAP * (cols - 1) as f32) / cols as f32;
    let rows = n.div_ceil(cols);
    let (area, _) = ui.allocate_exact_size(vec2(w, rows as f32 * h + (rows.saturating_sub(1)) as f32 * GAP), Sense::hover());
    (0..n).map(|i| Rect::from_min_size(area.min + vec2((i % cols) as f32 * (cw + GAP), (i / cols) as f32 * (h + GAP)), vec2(cw, h))).collect()
}

/// Titre discret au-dessus d'un groupe de tuiles (comme ceux des groupes de réglages).
fn heading(ui: &mut egui::Ui, title: &str) {
    ui.horizontal(|ui| {
        ui.add_space(4.0);
        ui.label(egui::RichText::new(title).size(14.0).family(egui::FontFamily::Name("bold".into())).color(ui.visuals().weak_text_color()));
    });
    ui.add_space(2.0);
}

/// Texte sur une ligne, coupé par « … » s'il dépasse `max_w`.
fn one_line(p: &egui::Painter, pos: Pos2, text: &str, font: FontId, color: Color32, max_w: f32) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping { max_width: max_w.max(20.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    let g = p.layout_job(job);
    p.galley(pos2(pos.x, pos.y - g.size().y / 2.0), g, color);
}

/// Textes d'une tuile : son nom court, et pour la bulle du survol le nom du réglage en entier et où il
/// se trouve dans les paramètres.
struct Tip<'a> {
    name: &'a str,
    title: &'a str,
    place: String,
}

/// Textes d'une tuile ; `cat` et `group` : rubrique et groupe de la ligne du réglage.
fn tip<'a>(name: &'a str, title: &'a str, cat: &str, group: &str) -> Tip<'a> {
    Tip { name, title, place: format!("{cat} › {group}") }
}

/// Une tuile : icône dans une pastille, nom court, et dessous l'état (« Activé », la valeur
/// choisie…) ; au survol, une bulle avec le nom du réglage en entier et où il se trouve. Activée, elle
/// est pleine de la couleur d'accent. Une tuile à liste a une flèche à droite.
fn tile(ui: &mut egui::Ui, rect: Rect, salt: &str, icon: &str, t: &Tip, state: &str, kind: &Kind) -> (egui::Response, bool) {
    let name = t.name;
    let resp = ui.interact(rect, ui.id().with(("quick_tile", salt)), Sense::click());
    let open = match kind {
        Kind::Menu => dropdown_open(ui, &resp),
        _ => {
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            false
        }
    };
    let v = ui.visuals().clone();
    let acc = accent_of(&v);
    let on = matches!(kind, Kind::Toggle(true));
    let hk = ui.ctx().animate_bool_with_time(resp.id.with("hov"), resp.hovered() || open, crate::motion::t(anim::HOVER));
    let ok = ui.ctx().animate_bool_with_time(resp.id.with("on"), on, crate::motion::t(anim::HOVER));
    let p = ui.painter();
    let off_bg = v.faint_bg_color.lerp_to_gamma(v.widgets.hovered.weak_bg_fill, 0.6 * hk);
    let on_bg = acc.lerp_to_gamma(on_accent(acc), 0.08 * hk);
    p.rect_filled(rect, 14.0, off_bg.lerp_to_gamma(on_bg, ok));
    if ok < 0.99 {
        p.rect_stroke(rect, 14.0, Stroke::new(1.0_f32, v.widgets.noninteractive.bg_stroke.color.lerp_to_gamma(acc, hk).gamma_multiply(1.0 - ok)));
    }
    let fg = v.text_color().lerp_to_gamma(on_accent(acc), ok);
    let sub = v.weak_text_color().lerp_to_gamma(on_accent(acc), ok);
    // pastille de l'icône : teinte légère de l'accent, ou de la couleur qui se lit sur l'accent
    let pad = Rect::from_center_size(pos2(rect.left() + 32.0, rect.center().y), vec2(36.0, 36.0));
    let pad_fill = acc.gamma_multiply(0.16).lerp_to_gamma(on_accent(acc).gamma_multiply(0.18), ok);
    p.rect_filled(pad, 11.0, pad_fill);
    p.text(pad.center(), Align2::CENTER_CENTER, icon, FontId::proportional(17.0), fg);
    let x = pad.right() + 12.0;
    let right = if matches!(kind, Kind::Menu | Kind::Link) { rect.right() - 34.0 } else { rect.right() - 12.0 };
    one_line(p, pos2(x, rect.center().y - 9.0), name, FontId::new(14.0, egui::FontFamily::Name("bold".into())), fg, right - x);
    one_line(p, pos2(x, rect.center().y + 10.0), state, FontId::proportional(12.5), sub, right - x);
    match kind {
        Kind::Menu => dropdown_arrow(p, pos2(rect.right() - 20.0, rect.center().y + 1.0), open, fg),
        Kind::Link => {
            p.text(pos2(rect.right() - 20.0, rect.center().y), Align2::CENTER_CENTER, icons::CHEVRON_RIGHT, FontId::proportional(15.0), sub);
        }
        Kind::Toggle(_) => {}
    }
    // (pas pendant que sa liste est ouverte)
    let resp = if open {
        resp
    } else {
        resp.on_hover_ui(|ui| {
            ui.label(egui::RichText::new(t.title).family(egui::FontFamily::Name("bold".into())).color(ui.visuals().text_color()));
            ui.label(egui::RichText::new(&t.place).size(12.5).color(ui.visuals().weak_text_color()));
        })
    };
    (resp, open)
}

/// Carte d'une rubrique : icône dans sa couleur, nom, ce qu'on y trouve. Elle se soulève au survol.
fn cat_card(ui: &mut egui::Ui, rect: Rect, icon: &str, name: &str, what: &str, tint: Color32) -> egui::Response {
    let resp = ui.interact(rect, ui.id().with(("quick_cat", name)), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let v = ui.visuals().clone();
    let acc = accent_of(&v);
    let hk = ui.ctx().animate_bool_with_time_and_easing(resp.id.with("hov"), resp.hovered(), crate::motion::t(anim::HOVER), egui::emath::easing::cubic_out);
    let r = rect.translate(vec2(0.0, -2.0 * hk));
    let p = ui.painter();
    p.rect_filled(r, 14.0, v.faint_bg_color.lerp_to_gamma(v.widgets.hovered.weak_bg_fill, 0.6 * hk));
    p.rect_stroke(r, 14.0, Stroke::new(1.0_f32, v.widgets.noninteractive.bg_stroke.color.lerp_to_gamma(acc, hk)));
    // tuile de l'icône : la couleur de la rubrique (comme dans la liste à gauche)
    let dark = v.dark_mode;
    let pad = Rect::from_center_size(pos2(r.left() + 32.0, r.center().y), vec2(36.0, 36.0));
    let soft = Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), if dark { 46 } else { 84 });
    let ink = if dark { tint.lerp_to_gamma(Color32::WHITE, 0.3) } else { tint.lerp_to_gamma(Color32::BLACK, 0.35) };
    p.rect_filled(pad, 11.0, soft);
    p.text(pad.center(), Align2::CENTER_CENTER, icon, FontId::proportional(17.0), ink);
    let x = pad.right() + 12.0;
    let w = r.right() - 34.0 - x;
    one_line(p, pos2(x, r.top() + 22.0), name, FontId::new(14.5, egui::FontFamily::Name("bold".into())), v.text_color(), w);
    // ce qu'on y trouve : deux lignes au plus
    let mut job = egui::text::LayoutJob::simple(what.to_owned(), FontId::proportional(12.5), v.weak_text_color(), w);
    job.wrap = egui::text::TextWrapping { max_width: w.max(20.0), max_rows: 2, break_anywhere: false, overflow_character: Some('…') };
    let g = p.layout_job(job);
    p.galley(pos2(x, r.top() + 34.0), g, v.weak_text_color());
    p.text(pos2(r.right() - 20.0, r.center().y), Align2::CENTER_CENTER, icons::CHEVRON_RIGHT, FontId::proportional(15.0), v.weak_text_color().lerp_to_gamma(acc, hk));
    resp
}

/// « Activé » ou « Désactivé ».
fn on_off(on: bool) -> &'static str {
    if on {
        tr("Activé")
    } else {
        tr("Désactivé")
    }
}

/// Une tuile à liste : la valeur choisie dessous, et la liste des valeurs sous la tuile.
/// Renvoie si la tuile est survolée ou sa liste ouverte.
fn menu_tile<T: PartialEq + Clone>(ui: &mut egui::Ui, rect: Rect, salt: &str, icon: &str, t: Tip, value: &mut T, options: &[(T, String)]) -> bool {
    let state = options.iter().find(|o| o.0 == *value).map(|o| o.1.clone()).unwrap_or_default();
    let (resp, open) = tile(ui, rect, salt, icon, &t, &state, &Kind::Menu);
    let hot = open || resp.hovered();
    dropdown_list(ui, &resp, open, |ui| {
        for (v, label) in options {
            if menu_item(ui, "", label, *v == *value, "").clicked() {
                *value = v.clone();
                close_dropdown(ui);
            }
        }
    });
    hot
}

/// Une tuile qui active ou désactive un réglage.
fn toggle_tile(ui: &mut egui::Ui, rect: Rect, icon: &str, t: Tip, on: &mut bool) {
    // (identifiant : le réglage et sa place, « Aperçu flottant » existe pour les captures et les vidéos)
    let salt = format!("{} {}", t.place, t.title);
    if tile(ui, rect, &salt, icon, &t, on_off(*on), &Kind::Toggle(*on)).0.clicked() {
        *on = !*on;
    }
}

impl App {
    pub(super) fn set_quick(&mut self, ui: &mut egui::Ui) {
        page_head(
            ui,
            icons::SLIDERS,
            tr("Réglages rapides"),
            tr("Les réglages les plus utilisés, en un clic, et toutes les rubriques. Comme sur les autres pages, « Enregistrer », en bas, applique les changements."),
        );
        let c = &mut self.cfg;
        // toutes les tuiles sur les mêmes colonnes, d'un groupe à l'autre
        let cols = columns(ui, MIN_W).min(9);
        // les groupes de 9 : le moins de colonnes pour le même nombre de rangées (5 + 4 plutôt que 8 + 1),
        // sinon une tuile se retrouvait seule sur sa ligne
        let cols = 9usize.div_ceil(9usize.div_ceil(cols));
        // ----- capture -----
        heading(ui, tr("Capture"));
        let r = grid_rects(ui, 9, cols, TILE_H);
        // où se trouvent ces réglages dans leurs rubriques (bulle du survol)
        let (cap, after, source) = (tr("Capture"), tr("Après la capture"), tr("Source"));
        let (files, saving) = (tr("Fichiers"), tr("Enregistrement"));
        toggle_tile(ui, r[0], icons::CLIPBOARD, tip(tr("Presse-papiers"), tr("Copier dans le presse-papiers"), cap, after), &mut c.clipboard);
        toggle_tile(ui, r[1], icons::PREVIEW, tip(tr("Aperçu flottant"), tr("Aperçu flottant"), cap, after), &mut c.preview);
        toggle_tile(ui, r[2], icons::SOUND, tip(tr("Bip sonore"), tr("Bip sonore"), cap, after), &mut c.sound);
        toggle_tile(ui, r[3], icons::FLASH, tip(tr("Clignotement"), tr("Clignotement de l'icône"), cap, after), &mut c.flash);
        toggle_tile(ui, r[4], icons::ZOOM_IN, tip(tr("Loupe"), tr("Loupe pendant la sélection"), cap, source), &mut c.loupe);
        menu_tile(ui, r[5], "format", icons::IMAGE, tip(tr("Format"), tr("Format"), files, saving), &mut c.format, &[("png".to_string(), "PNG".to_string()), ("jpg".to_string(), "JPEG".to_string())]);
        // délai : les valeurs du menu du tray, plus celle réglée ailleurs si elle n'y est pas
        let mut delays: Vec<(u32, String)> = [0u32, 3, 5, 10].iter().map(|&d| (d, if d == 0 { tr("Aucun").to_string() } else { format!("{d} s") })).collect();
        if !delays.iter().any(|d| d.0 == c.delay_secs) {
            delays.push((c.delay_secs, format!("{} s", c.delay_secs)));
        }
        menu_tile(ui, r[6], "delay", icons::TIMER, tip(tr("Délai"), tr("Délai avant capture"), cap, source), &mut c.delay_secs, &delays);
        menu_tile(
            ui,
            r[7],
            "monitor",
            icons::MONITOR,
            tip(tr("Écran"), tr("Écran à capturer"), cap, source),
            &mut c.monitor_mode,
            &[("primary".to_string(), tr("Principal").to_string()), ("cursor".to_string(), tr("Sous la souris").to_string()), ("all".to_string(), tr("Tous les écrans").to_string())],
        );
        // sous-dossiers : deux réglages, une seule tuile (comme dans le menu du tray)
        let mut folders = if c.folder_per_window { 1u8 } else if c.folder_per_month { 2 } else { 0 };
        let before = folders;
        menu_tile(ui, r[8], "folders", icons::FOLDER, tip(tr("Sous-dossiers"), tr("Sous-dossiers"), files, saving), &mut folders, &[(0, tr("Aucun").to_string()), (1, tr("Par fenêtre").to_string()), (2, tr("Par mois").to_string())]);
        if folders != before {
            c.folder_per_window = folders == 1;
            c.folder_per_month = folders == 2;
        }
        ui.add_space(18.0);
        // ----- vidéo -----
        heading(ui, tr("Vidéo"));
        let mut open_video = false;
        if c.video && crate::obsrt::installed() {
            // (comme dans les autres groupes : ce qui s'active d'abord, puis les listes ; le replay reste avec
            // ses deux listes)
            let r = grid_rects(ui, 9, cols, TILE_H);
            let (vid, sound, after) = (tr("Vidéo"), tr("Son"), tr("Après un clip ou un enregistrement"));
            toggle_tile(ui, r[0], icons::SOUND, tip(tr("Son du PC"), tr("Son du PC"), vid, sound), &mut c.video_audio);
            toggle_tile(ui, r[1], icons::MIC, tip(tr("Micro"), tr("Micro"), vid, sound), &mut c.video_mic);
            toggle_tile(ui, r[2], icons::AUDIO_LINES, tip(tr("Réduction de bruit"), tr("Réduction de bruit"), vid, sound), &mut c.video_mic_noise);
            toggle_tile(ui, r[3], icons::PREVIEW, tip(tr("Aperçu des vidéos"), tr("Aperçu flottant"), vid, after), &mut c.video_preview);
            toggle_tile(ui, r[4], icons::BELL, tip(tr("Notification"), tr("Notification discrète"), vid, after), &mut c.video_notify);
            toggle_tile(ui, r[5], icons::COPY, tip(tr("Copier le fichier"), tr("Copier le fichier"), vid, after), &mut c.video_copy);
            toggle_tile(ui, r[6], icons::MEMORY, tip(tr("Replay buffer"), tr("Replay buffer"), vid, tr("Replay buffer")), &mut c.video_buffer);
            // durée : celles de la page Vidéo, plus celle du fichier de réglages si elle n'y est pas
            let mut lengths: Vec<(u32, String)> = super::video_set::CLIP_SECS.iter().map(|&(s, l)| (s, l.to_string())).collect();
            if !lengths.iter().any(|l| l.0 == c.video_buffer_secs) {
                lengths.push((c.video_buffer_secs, format!("{} s", c.video_buffer_secs)));
            }
            menu_tile(ui, r[7], "clip_secs", icons::CLIP, tip(tr("Durée des clips"), tr("Durée des clips"), vid, tr("Replay buffer")), &mut c.video_buffer_secs, &lengths);
            let mut presets: Vec<(String, String)> = crate::vidcfg::PRESETS.iter().map(|p| (p.0.to_string(), tr(p.1).to_string())).collect();
            presets.push(("custom".into(), tr("Personnalisé").to_string()));
            menu_tile(ui, r[8], "video_preset", icons::VIDEO, tip(tr("Qualité vidéo"), tr("Préréglage"), vid, tr("Qualité")), &mut c.video_preset, &presets);
        } else {
            // la largeur de deux tuiles
            let r = grid_rects(ui, 1, cols, TILE_H);
            let r = Rect::from_min_size(r[0].min, vec2(r[0].width() * 2.0 + GAP, TILE_H).min(vec2(ui.available_width(), TILE_H)));
            let t = tip(tr("Capture vidéo"), tr("Capture vidéo"), tr("Vidéo"), tr("Moteur"));
            open_video = tile(ui, r, "video_off", icons::VIDEO, &t, tr("Désactivée. Clique pour l'activer dans la page Vidéo."), &Kind::Link).0.clicked();
        }
        ui.add_space(18.0);
        // ----- affichage -----
        heading(ui, tr("Affichage"));
        let r = grid_rects(ui, 3, cols, TILE_H);
        let themes: Vec<(String, String)> = THEMES.iter().map(|(k, n)| (k.to_string(), tr(n).to_string())).collect();
        menu_tile(ui, r[1], "theme", icons::PALETTE, tip(tr("Thème"), tr("Thème"), tr("Apparence"), tr("Thème")), &mut c.theme, &themes);
        // (les mêmes noms que sur la page Système)
        let langs: Vec<(String, String)> = LANGUAGES.iter().map(|(code, _, _)| (code.to_string(), lang_label(code))).collect();
        let lang_hot = menu_tile(ui, r[2], "lang", icons::LANGUAGE, tip(tr("Langue"), tr("Langue de l'interface"), tr("Système"), tr("Langue")), &mut c.language, &langs);
        // (le réglage dit « Désactiver » : la tuile, elle, est allumée quand les animations sont là)
        let mut anims = !c.no_anim;
        toggle_tile(ui, r[0], icons::SPARKLES, tip(tr("Animations"), tr("Animations"), tr("Apparence"), tr("Animations")), &mut anims);
        c.no_anim = !anims;
        ui.add_space(26.0);
        if open_video {
            self.set_cat = SetCat::Video;
        }
        // la liste des langues va s'ouvrir, ou est ouverte : la police chinoise est chargée pour « 中文 »
        self.lang_hot = lang_hot;
        // ----- toutes les rubriques -----
        heading(ui, tr("Toutes les rubriques"));
        let cats = [
            (SetCat::Shortcuts, icons::KEYBOARD, tr("Raccourcis"), tr("Les touches pour capturer, enregistrer et ouvrir la galerie")),
            (SetCat::Capture, icons::CAMERA, tr("Capture"), tr("Écran, résolution, délai, loupe, GIF, actions après une capture")),
            (SetCat::Video, icons::VIDEO, tr("Vidéo"), tr("Replay, qualité, son et micro, moteur vidéo")),
            (SetCat::Files, icons::FOLDER, tr("Fichiers"), tr("Dossier, noms des fichiers, format, rangement")),
            (SetCat::Look, icons::PALETTE, tr("Apparence"), tr("Thème, couleur d'accent, visionneuse, menu du tray")),
            (SetCat::Privacy, icons::SHIELD, tr("Confidentialité"), tr("Les fenêtres à ne jamais capturer ni filmer")),
            (SetCat::System, icons::SYSTEM, tr("Système"), tr("Langue, démarrage, sauvegarde des réglages, journal")),
        ];
        let r = grid_rects(ui, cats.len(), columns(ui, 240.0).min(cats.len()), 78.0);
        for (i, (cat, icon, name, what)) in cats.into_iter().enumerate() {
            if cat_card(ui, r[i], icon, name, what, cat_tint(cat as usize)).clicked() {
                self.set_cat = cat;
            }
        }
    }
}

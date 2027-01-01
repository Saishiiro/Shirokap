// Lecture d'une vidéo dans la visionneuse : barre flottante (lecture / pause, temps, progression) et
// gros bouton de lecture au centre quand elle est en pause.
use super::*;
use crate::vdec::Player;

/// « 0:12 », « 1:05 ».
fn time_label(secs: f64) -> String {
    crate::vidcfg::clock(secs.max(0.0).floor() as u64)
}

/// La durée : arrondie, comme sur la vignette et dans l'en-tête de la visionneuse.
fn dur_label(secs: f64) -> String {
    crate::vidcfg::length(secs)
}

/// Ce que la barre de lecture demande à la visionneuse.
#[derive(Default)]
pub(super) struct BarOut {
    /// la souris est sur la barre (elle reste alors affichée)
    pub over: bool,
    /// passer en plein écran (ou en sortir)
    pub full: bool,
    /// le volume a changé (à appliquer tout de suite) ; `commit` : à garder dans les réglages
    pub volume: bool,
    pub commit: bool,
}

/// La pilule de vitesse de la barre de lecture de la visionneuse.
const RATE_ID: &str = "video_rate";

/// « 1.5 », « 2 », « 0.25 »
pub(crate) fn trim_num(v: f32) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Vitesses de lecture proposées (visionneuse, éditeurs).
pub(crate) const RATES: [f32; 6] = [0.25, 0.5, 0.75, 1.0, 1.5, 2.0];

/// Pilule de la vitesse de lecture dans `rr` (« ×1 » ; pleine de la couleur d'accent quand la vitesse
/// n'est pas la normale) et son menu, qui s'ouvre au-dessus. Vrai si la vitesse a changé.
#[allow(clippy::too_many_arguments)]
pub(crate) fn rate_pill(ui: &mut egui::Ui, p: &egui::Painter, rr: Rect, id: egui::Id, rate: &mut f32, ready: bool, tip: &str) -> bool {
    let resp = ui.interact(rr, id, if ready { Sense::click() } else { Sense::hover() });
    let v = ui.visuals().clone();
    let (acc, text) = (accent_of(&v), v.text_color());
    let hov = ui.ctx().animate_bool_with_time(resp.id.with("h"), ready && resp.hovered(), crate::motion::t(0.12));
    let changed = *rate != 1.0;
    let round = rr.height() / 2.0;
    if changed {
        p.rect_filled(rr, round, acc.lerp_to_gamma(on_accent(acc), 0.12 * hov));
    } else {
        p.rect_filled(rr, round, v.widgets.hovered.weak_bg_fill.gamma_multiply(0.35 + 0.65 * hov));
        p.rect_stroke(rr, round, Stroke::new(1.0_f32, text.gamma_multiply(0.35)));
    }
    let fg = if changed { on_accent(acc) } else if ready { text } else { v.weak_text_color() };
    p.text(rr.center(), Align2::CENTER_CENTER, format!("×{}", trim_num(*rate)), FontId::proportional(13.5), fg);
    if ready && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let pop = rate_pop(id);
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(pop));
    }
    let resp = if ui.memory(|m| m.is_popup_open(pop)) { resp } else { resp.on_hover_text(tip) };
    let mut out = false;
    egui::popup::popup_above_or_below_widget(ui, pop, &resp, egui::AboveOrBelow::Above, egui::PopupCloseBehavior::CloseOnClick, |ui| {
        ui.set_min_width(200.0);
        menu_title(ui, icons::SPEED, tr("Vitesse de lecture"));
        // une vitesse hors de la liste (réglée par la vitesse finale) y prend sa place
        let mut rates = RATES.to_vec();
        if !rates.contains(rate) {
            rates.push(*rate);
            rates.sort_by(f32::total_cmp);
        }
        for r in rates {
            if menu_item(ui, "", &format!("×{}", trim_num(r)), *rate == r, "").clicked() && *rate != r {
                *rate = r;
                out = true;
            }
        }
    });
    out
}

/// Le menu de la pilule de vitesse `id`.
pub(crate) fn rate_pop(id: egui::Id) -> egui::Id {
    id.with("pop")
}

/// Petit bouton rond dessiné dans la barre (icône seule, cercle discret au survol).
pub(crate) fn round_btn(ui: &mut egui::Ui, p: &egui::Painter, c: Pos2, id: &str, icon: &str, tip: &str) -> egui::Response {
    let r = Rect::from_center_size(c, vec2(30.0, 30.0));
    let resp = ui.interact(r, egui::Id::new(id), Sense::click());
    let v = ui.visuals();
    let hk = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), crate::motion::t(anim::HOVER));
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if hk > 0.01 {
        p.circle_filled(c, 15.0, v.widgets.hovered.weak_bg_fill.gamma_multiply(hk));
    }
    p.text(c, Align2::CENTER_CENTER, icon, FontId::proportional(15.0), v.text_color());
    resp.on_hover_text(tip)
}

/// Longueur du curseur de volume.
pub(crate) const VOLUME_W: f32 = 70.0;

/// Le son du lecteur, sur la ligne `cy` : le bouton muet (M), puis le curseur de volume, qui finit à
/// `right`. `track` : le fond du curseur (il doit se voir sur la barre). Renvoie : le volume a changé (à
/// appliquer tout de suite), et il est à garder dans les réglages (clic, fin d'un glisser).
#[allow(clippy::too_many_arguments)]
pub(crate) fn volume_control(ui: &mut egui::Ui, p: &egui::Painter, cy: f32, right: f32, track: Color32, vol: &mut u32, muted: &mut bool, none: Option<&str>) -> (bool, bool) {
    let ctx = ui.ctx().clone();
    let v = ui.visuals().clone();
    let acc = accent_of(&v);
    let (mut changed, mut commit) = (false, false);
    let slider = Rect::from_min_max(pos2(right - VOLUME_W, cy - 3.0), pos2(right, cy + 3.0));
    // une vidéo sans aucun son : rien à régler, et pourquoi
    if let Some(why) = none {
        p.text(pos2(slider.min.x - 20.0, cy), Align2::CENTER_CENTER, icons::VOLUME_X, FontId::proportional(16.0), v.weak_text_color().gamma_multiply(0.7));
        p.rect_filled(slider, 3.0, track);
        ui.interact(Rect::from_min_max(pos2(slider.min.x - 35.0, cy - 15.0), pos2(right + 6.0, cy + 15.0)), egui::Id::new("video_no_sound"), Sense::hover()).on_hover_text(why);
        return (false, false);
    }
    let silent = *muted || *vol == 0;
    let vol_icon = if silent {
        icons::VOLUME_X
    } else if *vol < 50 {
        icons::VOLUME_1
    } else {
        icons::SOUND
    };
    let mute_tip = if silent { tr("Remettre le son (M)") } else { tr("Couper le son (M)") };
    if round_btn(ui, p, pos2(slider.min.x - 20.0, cy), "video_mute", vol_icon, mute_tip).clicked() {
        *muted = !*muted;
        if !*muted && *vol == 0 {
            *vol = 50;
        }
        changed = true;
        commit = true;
    }
    let rs = ui.interact(slider.expand2(vec2(6.0, 12.0)), egui::Id::new("video_volume"), Sense::click_and_drag());
    if rs.hovered() || rs.dragged() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if let Some(px) = rs.interact_pointer_pos().filter(|_| rs.dragged() || rs.clicked()) {
        let nv = (((px.x - slider.min.x) / slider.width()).clamp(0.0, 1.0) * 100.0).round() as u32;
        if nv != *vol || *muted {
            *vol = nv;
            *muted = false;
            changed = true;
        }
    }
    if rs.drag_stopped() || rs.clicked() {
        commit = true;
    }
    let sk = ctx.animate_bool_with_time(rs.id.with("h"), rs.hovered() || rs.dragged(), crate::motion::t(anim::HOVER));
    let track_v = slider.expand2(vec2(0.0, 1.0 * sk));
    p.rect_filled(track_v, track_v.height() / 2.0, track);
    let fv = if *muted { 0.0 } else { *vol as f32 / 100.0 };
    let done_v = Rect::from_min_max(track_v.min, pos2(track_v.min.x + track_v.width() * fv, track_v.max.y));
    p.rect_filled(done_v, track_v.height() / 2.0, if *muted { v.weak_text_color() } else { acc });
    p.circle_filled(pos2(done_v.max.x, cy), 4.5 + 1.5 * sk, if *muted { v.weak_text_color() } else { acc });
    rs.on_hover_text(format!("{} %", if *muted { 0 } else { *vol }));
    (changed, commit)
}

/// Barre de lecture en bas de l'image. `awake` : la souris a bougé il y a peu (en plein écran, pendant
/// la lecture, la barre se cache sinon). `scrub` : position de lecture qu'on glisse (et si la vidéo jouait avant).
/// `full` : la visionneuse est en plein écran ; `vol` (0 à 100) et `muted` : le son du lecteur ; `tvol` : le
/// volume de chaque piste audio (0 à 1), gardé d'une vidéo à l'autre ; `rate` : la vitesse de lecture
/// (appliquée ici au lecteur quand elle change).
#[allow(clippy::too_many_arguments)]
pub(super) fn video_controls(ui: &mut egui::Ui, area: Rect, pl: &mut Player, scrub: &mut Option<bool>, awake: bool, clip: bool, full: bool, vol: &mut u32, muted: &mut bool, tvol: &mut [f32; 8], rate: &mut f32) -> BarOut {
    let mut out = BarOut::default();
    let ctx = ui.ctx().clone();
    // le menu des vitesses ouvert garde aussi la barre affichée
    let rate_open = ctx.memory(|m| m.is_popup_open(rate_pop(egui::Id::new(RATE_ID))));
    // la fenêtre des pistes audio (avec les pistes séparées) : ouverte, elle garde la barre affichée
    let n = pl.audio_tracks();
    let open_id = egui::Id::new("video_tracks_open");
    let mut tracks_open = n > 1 && ctx.data(|d| d.get_temp::<bool>(open_id)).unwrap_or(false);
    let w = (area.width() - 48.0).clamp(260.0, 900.0);
    let bar = Rect::from_center_size(pos2(area.center().x, area.max.y - 18.0 - 23.0), vec2(w, 46.0));
    let over = ui.rect_contains_pointer(bar.expand(10.0));
    out.over = over;
    // fenêtre normale : la barre reste ; plein écran : elle se cache quand la souris ne bouge plus
    // pendant la lecture (le pointeur aussi), et revient dès qu'elle bouge
    let shown = !full || awake || over || !pl.playing() || scrub.is_some() || tracks_open || rate_open;
    if !shown && ui.rect_contains_pointer(area) {
        ctx.set_cursor_icon(egui::CursorIcon::None);
    }
    let k = ctx.animate_bool_with_time_and_easing(egui::Id::new("video_bar"), shown, crate::motion::t(0.3), egui::emath::easing::cubic_out);
    if k < 0.02 {
        return out;
    }
    let bar = bar.translate(vec2(0.0, 12.0 * (1.0 - k)));
    let v = ui.visuals().clone();
    let acc = accent_of(&v);
    let mut p = ui.painter_at(area);
    p.multiply_opacity(k);
    let shadow = egui::epaint::Shadow { offset: vec2(0.0, 6.0), blur: 20.0, spread: 0.0, color: Color32::from_black_alpha(90) };
    p.add(shadow.as_shape(bar, 23.0));
    p.rect_filled(bar, 23.0, v.window_fill.gamma_multiply(0.96));
    p.rect_stroke(bar, 23.0, Stroke::new(1.0_f32, v.widgets.noninteractive.bg_stroke.color));

    // lecture / pause
    let btn = Rect::from_center_size(pos2(bar.min.x + 25.0, bar.center().y), vec2(34.0, 34.0));
    let rb = ui.interact(btn, egui::Id::new("video_play"), Sense::click());
    let hk = ctx.animate_bool_with_time(rb.id.with("h"), rb.hovered(), crate::motion::t(anim::HOVER));
    if rb.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    p.circle_filled(btn.center(), 17.0, acc.gamma_multiply(0.85 + 0.15 * hk));
    let icon = if pl.playing() { icons::PAUSE } else { icons::PLAY };
    p.text(btn.center(), Align2::CENTER_CENTER, icon, FontId::proportional(15.0), on_accent(acc));
    if rb.on_hover_text(tr("Lecture / pause (Espace)")).clicked() {
        pl.toggle();
    }
    // 5 secondes en arrière / en avant
    let cy = bar.center().y;
    if round_btn(ui, &p, pos2(btn.max.x + 21.0, cy), "video_back5", icons::BACK_5, tr("5 s en arrière (J)")).clicked() {
        pl.seek(pl.pos() - 5.0);
    }
    if round_btn(ui, &p, pos2(btn.max.x + 53.0, cy), "video_fwd5", icons::FWD_5, tr("5 s en avant (L)")).clicked() {
        pl.seek(pl.pos() + 5.0);
    }
    // à droite : plein écran, puis le son (bouton muet et curseur)
    let fs_icon = if full { icons::EXIT_FULLSCREEN } else { icons::FULLSCREEN };
    let fs_tip = if full { tr("Quitter le plein écran (F11)") } else { tr("Plein écran (F11)") };
    if round_btn(ui, &p, pos2(bar.max.x - 25.0, cy), "video_full", fs_icon, fs_tip).clicked() {
        out.full = true;
    }
    let (changed, commit) = volume_control(ui, &p, cy, bar.max.x - 50.0, v.widgets.inactive.weak_bg_fill, vol, muted, no_sound(pl));
    out.volume |= changed;
    out.commit |= commit;
    // pistes audio : le bouton (la fenêtre est dessinée à la fin, par-dessus le reste)
    let tb = pos2(bar.max.x - 50.0 - VOLUME_W - 52.0, cy);
    if n > 1 {
        if tracks_open {
            p.circle_filled(tb, 15.0, v.widgets.hovered.weak_bg_fill);
        }
        if round_btn(ui, &p, tb, "video_tracks", icons::HEADPHONES, tr("Pistes audio")).clicked() {
            tracks_open = !tracks_open;
        }
    }
    // la vitesse de lecture, avant les pistes (ou le son)
    let rate_right = if n > 1 { tb.x - 15.0 - 6.0 } else { bar.max.x - 50.0 - VOLUME_W - 35.0 - 6.0 };
    let rr = Rect::from_min_max(pos2(rate_right - 46.0, cy - 13.0), pos2(rate_right, cy + 13.0));
    if rate_pill(ui, &p, rr, egui::Id::new(RATE_ID), rate, true, tr("Vitesse de lecture (le fichier garde sa vitesse)")) {
        pl.set_rate(*rate as f64);
    }

    // temps écoulé, barre de progression, durée (et l'étiquette « Clip »)
    let pos = pl.pos();
    let dur = pl.duration.max(0.001);
    let font = FontId::proportional(12.5);
    let mut x = btn.max.x + 80.0;
    // à la fin, le temps écoulé est la durée (pas une seconde de moins à cause de l'arrondi)
    let now = if pos >= dur - 0.05 { dur_label(dur) } else { time_label(pos) };
    // la place de la durée entière, quels que soient les chiffres : la barre ne bouge pas à chaque seconde
    let room = number_room(ui, &dur_label(dur), &font);
    p.text(pos2(x, bar.center().y), Align2::LEFT_CENTER, now, font.clone(), v.text_color());
    x += room + 12.0;
    let mut right = rr.min.x - 12.0;
    if clip {
        let g = p.layout_no_wrap("Clip".into(), FontId::new(11.5, egui::FontFamily::Name("bold".into())), on_accent(acc));
        let tag = Rect::from_min_size(pos2(right - g.size().x - 12.0, bar.center().y - g.size().y / 2.0 - 3.0), g.size() + vec2(12.0, 6.0));
        p.rect_filled(tag, 6.0, acc);
        p.galley(tag.min + vec2(6.0, 3.0), g, on_accent(acc));
        right = tag.min.x - 12.0;
    }
    let end = p.text(pos2(right, bar.center().y), Align2::RIGHT_CENTER, dur_label(dur), font, v.weak_text_color());
    let track = Rect::from_min_max(pos2(x, bar.center().y - 3.0), pos2(end.min.x - 12.0, bar.center().y + 3.0));
    let hit = track.expand2(vec2(6.0, 12.0));
    let rt = ui.interact(hit, egui::Id::new("video_track"), Sense::click_and_drag());
    let at = |px: f32| (((px - track.min.x) / track.width().max(1.0)).clamp(0.0, 1.0) as f64) * dur;
    if rt.hovered() || rt.dragged() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if rt.drag_started() {
        *scrub = Some(pl.playing());
        pl.pause();
    }
    if let Some(px) = rt.interact_pointer_pos().filter(|_| rt.dragged() || rt.clicked()) {
        let t = at(px.x);
        if (t - pl.pos()).abs() > 1.0 / 60.0 {
            pl.seek(t);
        }
    }
    if rt.drag_stopped() {
        if *scrub == Some(true) {
            pl.play();
        }
        *scrub = None;
    }
    let tk = ctx.animate_bool_with_time(rt.id.with("h"), rt.hovered() || rt.dragged(), crate::motion::t(anim::HOVER));
    let track = track.expand2(vec2(0.0, 1.5 * tk));
    p.rect_filled(track, track.height() / 2.0, v.widgets.inactive.weak_bg_fill);
    let frac = (pl.pos() / dur).clamp(0.0, 1.0) as f32;
    let done = Rect::from_min_max(track.min, pos2(track.min.x + track.width() * frac, track.max.y));
    p.rect_filled(done, track.height() / 2.0, acc);
    p.circle_filled(pos2(done.max.x, track.center().y), 5.0 + 2.5 * tk, acc);
    // l'instant sous la souris
    if let Some(hp) = rt.hover_pos().filter(|_| !rt.dragged()) {
        let g = p.layout_no_wrap(time_label(at(hp.x)), FontId::proportional(12.0), v.text_color());
        let tip = Rect::from_center_size(pos2(hp.x, bar.min.y - 16.0), g.size() + vec2(14.0, 8.0));
        p.rect_filled(tip, 8.0, v.window_fill);
        p.rect_stroke(tip, 8.0, Stroke::new(1.0_f32, v.widgets.noninteractive.bg_stroke.color));
        p.galley(tip.center() - g.size() / 2.0, g, v.text_color());
    }
    if n > 1 {
        if tracks_open && track_menu(ui, &p, &v, acc, area, tb, 23.0, pl, tvol, &mut tracks_open) {
            out.over = true;
        }
        ctx.data_mut(|d| d.insert_temp(open_id, tracks_open));
    }
    out
}

/// Nom et icône de la piste `k` sur `n`. Trois pistes : celles de Shirokap avec les pistes séparées (le
/// mélange, le son du PC, le micro) ; sinon, des pistes numérotées.
pub(crate) fn track_label(n: usize, k: usize) -> (String, &'static str) {
    if n == 3 {
        match k {
            0 => (tr("Mélange").to_string(), icons::AUDIO_LINES),
            1 => (tr("Son du PC").to_string(), icons::HEADPHONES),
            _ => (tr("Micro").to_string(), icons::MIC),
        }
    } else {
        (trf("Piste {0}", &[&(k + 1)]), icons::AUDIO_LINES)
    }
}

/// Une vidéo sans aucun son : pourquoi (pas de piste, ou toutes coupées à l'export).
pub(crate) fn no_sound(pl: &Player) -> Option<&'static str> {
    let n = pl.audio_tracks();
    if n == 0 {
        Some(tr("Cette vidéo n'a pas de son"))
    } else {
        (0..n).all(|k| pl.track_muted(k)).then(|| tr("Cette vidéo n'a plus de son : il a été coupé à l'export"))
    }
}

/// Une piste coupée à l'export, dans une liste de pistes : grisée, avec la raison.
pub(crate) fn muted_track(ui: &egui::Ui, p: &egui::Painter, v: &egui::Visuals, row: Rect, n: usize, k: usize) {
    let col = v.weak_text_color();
    let y = row.center().y;
    p.text(pos2(row.min.x + 15.0, y), Align2::CENTER_CENTER, icons::VOLUME_X, FontId::proportional(15.0), col);
    p.text(pos2(row.min.x + 34.0, y), Align2::LEFT_CENTER, track_label(n, k).0, FontId::proportional(13.5), col);
    let g = p.layout_no_wrap(tr("coupée à l'export").to_string(), FontId::proportional(12.5), v.text_color());
    let tag = Rect::from_min_size(pos2(row.max.x - 8.0 - g.size().x - 18.0, y - 11.0), vec2(g.size().x + 18.0, 22.0));
    p.rect_filled(tag, 11.0, v.widgets.inactive.weak_bg_fill);
    p.galley(tag.center() - g.size() / 2.0, g, v.text_color());
    ui.interact(row, ui.id().with(("muted_track", k)), Sense::hover()).on_hover_text(tr("Cette piste a été coupée à l'export : elle ne contient plus aucun son"));
}

/// La piste `k` cliquée. Le mélange (piste 1) se joue seul ; une autre piste choisie le remplace (on peut
/// en écouter plusieurs ensemble), et il revient quand plus aucune ne l'est.
fn toggle_track(pl: &mut Player, k: usize, n: usize) {
    if k == 0 {
        pl.set_track(0, true);
        for j in 1..n {
            pl.set_track(j, false);
        }
    } else {
        let on = pl.track(k).0;
        pl.set_track(k, !on);
        let others = (1..n).any(|j| pl.track(j).0);
        pl.set_track(0, !others);
    }
}

/// Place de la fenêtre des pistes audio (`n` pistes) : au-dessus de la barre (son haut est `half` px
/// au-dessus de son centre), calée à droite du bouton `anchor`.
pub(crate) fn track_menu_rect(area: Rect, anchor: Pos2, half: f32, n: usize) -> Rect {
    let (row_h, pad, sep, w) = (34.0, 8.0, 9.0, 290.0);
    let h = pad * 2.0 + row_h * n.min(8) as f32 + sep;
    let right = (anchor.x + 60.0).min(area.max.x - 12.0);
    let bottom = anchor.y - half - 10.0;
    Rect::from_min_max(pos2((right - w).max(area.min.x + 12.0), bottom - h), pos2(right, bottom))
}

/// Fenêtre des pistes audio, au-dessus de son bouton (`anchor`, au milieu d'une barre haute de deux
/// fois `half`) : chaque piste, jouée ou non, et son volume. Un clic à côté la ferme. Vrai si la souris
/// est dessus. (Visionneuse et éditeur vidéo.)
#[allow(clippy::too_many_arguments)]
pub(crate) fn track_menu(ui: &mut egui::Ui, p: &egui::Painter, v: &egui::Visuals, acc: Color32, area: Rect, anchor: Pos2, half: f32, pl: &mut Player, tvol: &mut [f32; 8], open: &mut bool) -> bool {
    let ctx = ui.ctx().clone();
    let n = pl.audio_tracks().min(tvol.len());
    let (row_h, pad, sep, w) = (34.0, 8.0, 9.0, 290.0);
    let menu = track_menu_rect(area, anchor, half, n);
    let ptr = ctx.input(|i| i.pointer.interact_pos());
    if ctx.input(|i| i.pointer.any_pressed()) && ptr.is_some_and(|q| !menu.contains(q) && q.distance(anchor) > 16.0) {
        *open = false;
        return false;
    }
    // la fenêtre prend les clics à sa place (pas de lecture / pause sur l'image dessous)
    let blocker = ui.interact(menu, egui::Id::new("video_tracks_menu"), Sense::click_and_drag());
    let over = blocker.hovered() || ui.rect_contains_pointer(menu);
    let shadow = egui::epaint::Shadow { offset: vec2(0.0, 6.0), blur: 20.0, spread: 0.0, color: Color32::from_black_alpha(90) };
    p.add(shadow.as_shape(menu, 14.0));
    p.rect_filled(menu, 14.0, v.window_fill.gamma_multiply(0.97));
    p.rect_stroke(menu, 14.0, Stroke::new(1.0_f32, v.widgets.noninteractive.bg_stroke.color));
    for k in 0..n {
        let y0 = menu.min.y + pad + row_h * k as f32 + if k > 0 { sep } else { 0.0 };
        let row = Rect::from_min_size(pos2(menu.min.x + 6.0, y0), vec2(w - 12.0, row_h));
        if k == 1 {
            // le mélange, puis les pistes séparées
            let y = y0 - sep / 2.0;
            p.line_segment([pos2(menu.min.x + 14.0, y), pos2(menu.max.x - 14.0, y)], Stroke::new(1.0_f32, v.widgets.noninteractive.bg_stroke.color));
        }
        let slider = Rect::from_min_max(pos2(row.max.x - 62.0 - 92.0, row.center().y - 3.0), pos2(row.max.x - 62.0, row.center().y + 3.0));
        // coupée à l'export : son nom et ce qu'elle est devenue, rien à régler
        if pl.track_muted(k) {
            muted_track(ui, p, v, row, n, k);
            continue;
        }
        // nom et icône : un clic joue ou coupe la piste
        let lab = Rect::from_min_max(row.min, pos2(slider.min.x - 12.0, row.max.y));
        let rl = ui.interact(lab, egui::Id::new(("video_track", k)), Sense::click());
        if rl.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            p.rect_filled(lab, 9.0, v.widgets.hovered.weak_bg_fill);
        }
        if rl.on_hover_text(tr("Jouer ou couper cette piste")).clicked() {
            toggle_track(pl, k, n);
        }
        // volume de la piste
        let rs = ui.interact(slider.expand2(vec2(6.0, 10.0)), egui::Id::new(("video_track_vol", k)), Sense::click_and_drag());
        if rs.hovered() || rs.dragged() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if let Some(px) = rs.interact_pointer_pos().filter(|_| rs.dragged() || rs.clicked()) {
            let nv = (((px.x - slider.min.x) / slider.width()).clamp(0.0, 1.0) * 100.0).round() / 100.0;
            pl.set_track_volume(k, nv);
            if let Some(t) = tvol.get_mut(k) {
                *t = nv;
            }
        }
        let (on, vol) = pl.track(k);
        let (name, icon) = track_label(n, k);
        let col = if on { v.text_color() } else { v.weak_text_color() };
        p.text(pos2(lab.min.x + 15.0, row.center().y), Align2::CENTER_CENTER, if on { icon } else { icons::VOLUME_X }, FontId::proportional(15.0), if on { acc } else { col });
        p.text(pos2(lab.min.x + 34.0, row.center().y), Align2::LEFT_CENTER, name, FontId::proportional(13.5), col);
        let sk = ctx.animate_bool_with_time(rs.id.with("h"), rs.hovered() || rs.dragged(), crate::motion::t(anim::HOVER));
        let tr_v = slider.expand2(vec2(0.0, 1.0 * sk));
        p.rect_filled(tr_v, tr_v.height() / 2.0, v.widgets.inactive.weak_bg_fill);
        let done = Rect::from_min_max(tr_v.min, pos2(tr_v.min.x + tr_v.width() * vol.min(1.0), tr_v.max.y));
        let fill = if on { acc } else { v.weak_text_color() };
        p.rect_filled(done, tr_v.height() / 2.0, fill);
        p.circle_filled(pos2(done.max.x, row.center().y), 4.5 + 1.5 * sk, fill);
        p.text(pos2(row.max.x - 8.0, row.center().y), Align2::RIGHT_CENTER, format!("{} %", (vol * 100.0).round() as u32), FontId::proportional(12.5), col);
    }
    over
}

/// Gros bouton de lecture au centre de l'image, quand la vidéo est en pause. Vrai si on clique dessus.
pub(super) fn play_overlay(ui: &mut egui::Ui, center: Pos2, paused: bool) -> bool {
    let k = ui.ctx().animate_bool_with_time(egui::Id::new("video_big_play"), paused, crate::motion::t(0.2));
    if k < 0.02 {
        return false;
    }
    let r = Rect::from_center_size(center, vec2(76.0, 76.0));
    let resp = ui.interact(r, egui::Id::new("video_big_play_btn"), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let hk = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), crate::motion::t(anim::HOVER));
    let mut p = ui.painter().clone();
    p.multiply_opacity(k);
    let rad = 34.0 * (0.85 + 0.15 * k) + 3.0 * hk;
    p.circle_filled(center, rad, Color32::from_black_alpha(150));
    p.circle_stroke(center, rad, Stroke::new(1.5_f32, Color32::from_white_alpha(120)));
    p.text(center + vec2(2.0, 0.0), Align2::CENTER_CENTER, icons::PLAY, FontId::proportional(28.0), Color32::WHITE);
    resp.clicked() && paused
}

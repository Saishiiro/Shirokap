// Lecture d'une vidéo dans la visionneuse : barre flottante (lecture / pause, temps, progression) et
// gros bouton de lecture au centre quand elle est en pause.
use super::*;
use crate::vdec::Player;

/// « 0:12 », « 1:05 ».
fn time_label(secs: f64) -> String {
    crate::vidcfg::clock(secs.max(0.0).floor() as u64)
}

/// Barre de lecture en bas de l'image. `awake` : la souris a bougé il y a peu (pendant la lecture, la
/// barre se cache sinon). `scrub` : position de lecture qu'on glisse (et si la vidéo jouait avant).
/// Renvoie vrai si la souris est sur la barre (elle reste alors affichée).
pub(super) fn video_controls(ui: &mut egui::Ui, area: Rect, pl: &mut Player, scrub: &mut Option<bool>, awake: bool, clip: bool) -> bool {
    let ctx = ui.ctx().clone();
    let w = (area.width() - 48.0).clamp(200.0, 760.0);
    let bar = Rect::from_center_size(pos2(area.center().x, area.max.y - 18.0 - 23.0), vec2(w, 46.0));
    let over = ui.rect_contains_pointer(bar.expand(10.0));
    let shown = awake || over || !pl.playing() || scrub.is_some();
    let k = ctx.animate_bool_with_time_and_easing(egui::Id::new("video_bar"), shown, 0.3, egui::emath::easing::cubic_out);
    if k < 0.02 {
        return false;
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
    let hk = ctx.animate_bool_with_time(rb.id.with("h"), rb.hovered(), anim::HOVER);
    if rb.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    p.circle_filled(btn.center(), 17.0, acc.gamma_multiply(0.85 + 0.15 * hk));
    let icon = if pl.playing() { icons::PAUSE } else { icons::PLAY };
    p.text(btn.center(), Align2::CENTER_CENTER, icon, FontId::proportional(15.0), on_accent(acc));
    if rb.on_hover_text(tr("Lecture / pause (Espace)")).clicked() {
        pl.toggle();
    }

    // temps écoulé, barre de progression, durée (et l'étiquette « Clip »)
    let pos = pl.pos();
    let dur = pl.duration.max(0.001);
    let font = FontId::proportional(12.5);
    let mut x = btn.max.x + 12.0;
    let cur = p.text(pos2(x, bar.center().y), Align2::LEFT_CENTER, time_label(pos), font.clone(), v.text_color());
    x = cur.max.x + 12.0;
    let mut right = bar.max.x - 18.0;
    if clip {
        let g = p.layout_no_wrap("Clip".into(), FontId::new(11.5, egui::FontFamily::Name("bold".into())), on_accent(acc));
        let tag = Rect::from_min_size(pos2(right - g.size().x - 12.0, bar.center().y - g.size().y / 2.0 - 3.0), g.size() + vec2(12.0, 6.0));
        p.rect_filled(tag, 6.0, acc);
        p.galley(tag.min + vec2(6.0, 3.0), g, on_accent(acc));
        right = tag.min.x - 12.0;
    }
    let end = p.text(pos2(right, bar.center().y), Align2::RIGHT_CENTER, time_label(dur), font, v.weak_text_color());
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
    let tk = ctx.animate_bool_with_time(rt.id.with("h"), rt.hovered() || rt.dragged(), anim::HOVER);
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
    over
}

/// Gros bouton de lecture au centre de l'image, quand la vidéo est en pause. Vrai si on clique dessus.
pub(super) fn play_overlay(ui: &mut egui::Ui, center: Pos2, paused: bool) -> bool {
    let k = ui.ctx().animate_bool_with_time(egui::Id::new("video_big_play"), paused, 0.2);
    if k < 0.02 {
        return false;
    }
    let r = Rect::from_center_size(center, vec2(76.0, 76.0));
    let resp = ui.interact(r, egui::Id::new("video_big_play_btn"), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let hk = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), anim::HOVER);
    let mut p = ui.painter().clone();
    p.multiply_opacity(k);
    let rad = 34.0 * (0.85 + 0.15 * k) + 3.0 * hk;
    p.circle_filled(center, rad, Color32::from_black_alpha(150));
    p.circle_stroke(center, rad, Stroke::new(1.5_f32, Color32::from_white_alpha(120)));
    p.text(center + vec2(2.0, 0.0), Align2::CENTER_CENTER, icons::PLAY, FontId::proportional(28.0), Color32::WHITE);
    resp.clicked() && paused
}

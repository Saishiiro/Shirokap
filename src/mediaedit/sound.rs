//! « Son » : ce que contiendra le fichier enregistré, piste par piste (gardée ou coupée, son volume). À
//! part du casque de la barre de lecture, qui choisit seulement ce qu'on écoute.
use super::*;
use crate::gallery::ui_kit::menu_title;
use crate::gallery::vplayer::track_label;

/// Fait entendre au lecteur le son du fichier tel qu'il sera.
pub(super) fn listen(pl: &mut Player, s: &Sound, tvol: &mut [f32; 8]) {
    let n = pl.audio_tracks();
    // avec les pistes séparées : le son du PC et le micro à leur volume, sinon le mélange tel quel
    let split = n == 3 && !s.plain(n);
    for k in 0..n.min(tvol.len()) {
        let v = if n == 3 && k == 0 { 1.0 } else { s.gain(k) };
        if n == 3 {
            pl.set_track(k, if split { k > 0 && v > 0.0 } else { k == 0 });
        }
        tvol[k] = v;
        pl.set_track_volume(k, v);
    }
}

impl MediaEdit {
    /// Le bouton « Son » et son menu.
    pub(super) fn sound_menu(&mut self, ui: &mut egui::Ui) {
        let n = self.n_tracks;
        let plain = self.edit.sound.plain(n);
        let rows = Sound::rows(n);
        let muted = rows.clone().all(|k| self.edit.sound.gain(k) == 0.0 || self.cut_tracks[k]);
        // une seule piste : son volume se lit sur le bouton
        let label = if muted {
            format!("{}  {}", icons::VOLUME_X, tr("Son coupé"))
        } else if rows.len() == 1 && !plain {
            format!("{}  {} {:.0} %", icons::SOUND, tr("Son"), self.edit.sound.gain(rows.start) * 100.0)
        } else {
            format!("{}  {}", icons::SOUND, tr("Son"))
        };
        let r = dropdown(ui, &label, !plain, |ui| {
            const W: f32 = 370.0;
            ui.set_min_width(W);
            ui.set_max_width(W);
            menu_title(ui, icons::SOUND, tr("Son du fichier"));
            ui.add_space(2.0);
            let mut s = self.edit.sound;
            for k in rows.clone() {
                self.sound_row(ui, &mut s, n, k);
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                if ui.add_enabled(!s.plain(n), egui::Button::new(tr("Remettre à 100 %"))).clicked() {
                    s = Sound::default();
                }
            });
            ui.add_space(4.0);
            ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                let weak = ui.visuals().weak_text_color().lerp_to_gamma(ui.visuals().text_color(), 0.45);
                let mut note = |t: &str, c: Color32| {
                    egui::Frame::none().inner_margin(egui::Margin { left: 10.0, right: 10.0, top: 0.0, bottom: 5.0 }).show(ui, |ui| {
                        ui.add(egui::Label::new(egui::RichText::new(t).size(13.0).color(c)).wrap());
                    });
                };
                if n == 3 {
                    note(tr("Le mélange (la piste lue partout) est refait avec ces volumes, et les pistes séparées restent dans le fichier. Une piste coupée y devient silencieuse."), weak);
                }
                if Sound::rows(n).any(|k| s.gain(k) > 1.0) {
                    note(tr("Au-delà de 100 %, une protection évite que le son sature."), weak);
                }
                note(tr("Tu entends le résultat tout de suite. Le casque et le volume de la barre de lecture changent seulement ce que tu entends, pas le fichier."), weak);
            });
            if s != self.edit.sound {
                let mut e = self.edit.clone();
                e.sound = s;
                self.change(e, "sound");
            }
        });
        r.on_hover_text(tr("Volume de chaque piste dans le fichier enregistré"));
    }

    /// Une piste : gardée ou coupée (un clic sur son nom), son volume.
    fn sound_row(&self, ui: &mut egui::Ui, s: &mut Sound, n: usize, k: usize) {
        let (name, icon) = if n == 1 { (tr("Son de la vidéo").to_string(), icons::SOUND) } else { track_label(n, k) };
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
        let v = ui.visuals().clone();
        // coupée par un export d'avant : plus rien à régler
        if self.cut_tracks[k] {
            let p = ui.painter().clone();
            crate::gallery::vplayer::muted_track(ui, &p, &v, row.shrink2(vec2(5.0, 0.0)), n, k);
            return;
        }
        let (on, vol) = s.0[k];
        let lab = Rect::from_min_max(row.min + vec2(2.0, 3.0), pos2(row.min.x + 146.0, row.max.y - 3.0));
        let rl = ui.interact(lab, ui.id().with(("sound_track", k)), Sense::click());
        if rl.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            ui.painter().rect_filled(lab, 9.0, v.widgets.hovered.weak_bg_fill);
        }
        let col = if on { v.text_color() } else { v.weak_text_color() };
        let p = ui.painter().with_clip_rect(lab.intersect(ui.clip_rect()));
        p.text(pos2(lab.min.x + 18.0, lab.center().y), Align2::CENTER_CENTER, if on { icon } else { icons::VOLUME_X }, FontId::proportional(16.0), if on { accent_of(&v) } else { col });
        p.text(pos2(lab.min.x + 36.0, lab.center().y), Align2::LEFT_CENTER, name, FontId::proportional(14.0), col);
        if rl.on_hover_text(if on { tr("Couper cette piste dans le fichier") } else { tr("Remettre cette piste dans le fichier") }).clicked() {
            s.0[k].0 = !on;
        }
        // le volume, de 5 en 5 au curseur ; la valeur précise à côté
        let mut pct = (vol * 100.0).round();
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(lab.max.x + 10.0, row.min.y), row.max - vec2(8.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        ui.add_enabled_ui(on, |ui| {
            ui.spacing_mut().slider_width = 112.0;
            ui.add(egui::Slider::new(&mut pct, 0.0..=crate::montage::VOL_MAX * 100.0).step_by(5.0).show_value(false));
            number(ui, egui::DragValue::new(&mut pct).range(0.0..=crate::montage::VOL_MAX * 100.0).speed(1.0).fixed_decimals(0).suffix(" %"), "200 %");
        });
        if (pct / 100.0 - vol).abs() > 0.004 {
            s.0[k].1 = pct / 100.0;
        }
    }
}

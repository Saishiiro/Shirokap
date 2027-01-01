// Import de fichiers dans la galerie : bouton « Importer… », fichiers glissés sur la fenêtre, avancement
// et résultat. (La copie elle-même : voir `import.rs`.)
use super::*;
use crate::import::{Job, Report, EXTENSIONS};

/// L'avancement ne se montre que si l'import dure un peu (une photo est là tout de suite).
const SHOW_AFTER: Duration = Duration::from_millis(350);

impl App {
    /// Importe ces fichiers (à la suite de ceux en cours).
    pub(super) fn import(&mut self, ctx: &egui::Context, mut files: Vec<PathBuf>) {
        self.import_next.append(&mut files);
        if self.import.is_none() && !self.import_next.is_empty() {
            let wake = ctx.clone();
            self.import = Some(Job::start(std::mem::take(&mut self.import_next), PathBuf::from(&self.cfg.save_dir), self.cfg.folder_per_kind, move || wake.request_repaint()));
        }
    }

    /// Fenêtre de Windows pour choisir les fichiers à importer.
    pub(super) fn pick_import(&mut self, ctx: &egui::Context) {
        if let Some(f) = rfd::FileDialog::new().add_filter(tr("Images, GIF et vidéos"), &EXTENSIONS).pick_files() {
            self.import(ctx, f);
        }
    }

    /// À chaque image, sur toutes les pages : fichiers déposés, avancement, fin de l'import.
    pub(super) fn import_tick(&mut self, ctx: &egui::Context) {
        let (mut dropped, hover) = ctx.input(|i| (i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect::<Vec<_>>(), !i.raw.hovered_files.is_empty()));
        dropped.append(&mut dropfiles::take()); // (Shirokap en administrateur)
        if !dropped.is_empty() {
            log(&format!("import: {} file(s) dropped on the window", dropped.len()));
            self.import(ctx, dropped);
        }
        if hover {
            self.drop_hint(ctx);
        }
        let Some(job) = &self.import else { return };
        if let Some(r) = job.result() {
            self.import = None;
            self.imported(&r);
            self.import(ctx, Vec::new()); // ceux déposés entre-temps
            ctx.request_repaint();
            return;
        }
        let left = SHOW_AFTER.saturating_sub(job.since.elapsed());
        if !left.is_zero() {
            ctx.request_repaint_after(left);
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(100));
        let k = job.progress();
        let acc = self.shown_acc;
        let mut cancel = false;
        egui::Area::new(egui::Id::new("import")).anchor(Align2::RIGHT_BOTTOM, vec2(-22.0, -56.0)).order(egui::Order::Foreground).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).inner_margin(egui::Margin { left: 16.0, right: 6.0, top: 6.0, bottom: 6.0 }).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(icons::IMAGE_PLUS).size(17.0).color(acc));
                    // la place de « 100 % » : la fenêtre ne s'élargit pas pendant l'avancement
                    let font = egui::TextStyle::Body.resolve(ui.style());
                    let room = number_room(ui, &trf("Import… {0} %", &[&100]), &font);
                    let (l, _) = ui.allocate_exact_size(vec2(room, ui.spacing().interact_size.y), Sense::hover());
                    ui.painter().text(l.left_center(), Align2::LEFT_CENTER, trf("Import… {0} %", &[&((k * 100.0) as u32)]), font, ui.visuals().text_color());
                    let (r, _) = ui.allocate_exact_size(vec2(120.0, 6.0), Sense::hover());
                    let p = ui.painter();
                    p.rect_filled(r, 3.0, ui.visuals().widgets.inactive.weak_bg_fill);
                    p.rect_filled(Rect::from_min_size(r.min, vec2(r.width() * k, r.height())), 3.0, acc);
                    ui.add_space(4.0);
                    cancel = ghost(ui, "", tr("Annuler")).clicked();
                });
            });
        });
        if cancel {
            job.cancel();
            self.import_next.clear();
        }
    }

    /// Des fichiers passent au-dessus de la fenêtre : on peut les déposer.
    fn drop_hint(&self, ctx: &egui::Context) {
        let screen = ctx.screen_rect();
        let acc = self.shown_acc;
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("drop_hint")));
        p.rect_filled(screen, 0.0, self.shown_pal.bg.gamma_multiply(0.72));
        let zone = screen.shrink(18.0);
        p.rect_filled(zone, 18.0, acc.gamma_multiply(0.10));
        p.rect_stroke(zone, 18.0, Stroke::new(2.0_f32, acc));
        let text = p.layout_no_wrap(tr("Dépose les fichiers pour les importer").to_string(), FontId::new(17.0, egui::FontFamily::Name("bold".into())), on_accent(acc));
        let icon = p.layout_no_wrap(icons::IMAGE_PLUS.to_string(), FontId::proportional(20.0), on_accent(acc));
        let w = icon.size().x + 10.0 + text.size().x;
        let pill = Rect::from_center_size(zone.center(), vec2(w + 44.0, 52.0));
        p.rect_filled(pill, 26.0, acc);
        let x = pill.left() + 22.0;
        let tx = x + icon.size().x + 10.0;
        p.galley(pos2(x, pill.center().y - icon.size().y / 2.0), icon, on_accent(acc));
        p.galley(pos2(tx, pill.center().y - text.size().y / 2.0), text, on_accent(acc));
    }

    /// L'import est fini : la liste est relue, un message dit ce qui a été fait, et la grille montre les
    /// fichiers importés, sélectionnés (ils se rangent à leur date, donc pas forcément en haut).
    fn imported(&mut self, r: &Report) {
        // la visionneuse reste sur la capture affichée (la liste a changé)
        let shown = self.view.and_then(|v| self.items.get(v)).map(|i| i.path.clone());
        self.items = list_items(&self.cfg.save_dir);
        self.view = shown.and_then(|s| self.items.iter().position(|i| i.path == s));
        self.shown_view = self.view;
        self.thumb_rects.clear();
        let mut said: Vec<String> = Vec::new();
        for (n, text) in [
            (r.added.len(), "{0} fichier(s) importé(s)"),
            (r.known.len(), "{0} déjà dans la galerie"),
            (r.refused, "{0} ignoré(s) : format non pris en charge"),
            (r.failed, "{0} en échec (voir le journal)"),
        ] {
            if n > 0 {
                said.push(trf(text, &[&n]));
            }
        }
        if r.cancelled {
            said.push(tr("import annulé").to_string());
        }
        let good = !r.added.is_empty() || !r.known.is_empty();
        self.status = ic(if good && r.failed == 0 { icons::SUCCESS } else { icons::ALERT }, &said.join(" · "));
        // on ne dérange pas ce qui est ouvert (visionneuse, éditeur, comparaison, autre onglet)
        let got: HashSet<PathBuf> = r.added.iter().chain(&r.known).cloned().collect();
        if got.is_empty() || self.tab != Tab::Gallery || self.view.is_some() || self.editor.is_some() || self.compare.is_some() {
            return;
        }
        self.home = false;
        self.folder.clear();
        self.search.clear();
        self.favs_only = false;
        // l'onglet de leur type s'ils sont tous pareils, « Tout » sinon (rien ne change s'ils y sont déjà)
        if self.kind != 0 && got.iter().any(|p| kind_of(p) != self.kind) {
            let k = got.iter().next().map(|p| kind_of(p)).unwrap_or(0);
            self.kind = if got.iter().all(|p| kind_of(p) == k) { k } else { 0 };
        }
        self.bring_back = self.visible().into_iter().find(|&i| got.contains(&self.items[i].path));
        self.sel = got;
    }
}

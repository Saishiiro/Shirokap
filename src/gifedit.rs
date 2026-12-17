//! Éditeur de GIF : couper en morceaux et en enlever, changer la vitesse, recadrer, redimensionner, avec
//! annuler / rétablir et le poids estimé du résultat. S'ouvre dans la galerie à la place de l'éditeur
//! d'annotations quand la capture est un GIF.
//!
//! Le montage lui-même (morceaux, vitesse, recadrage, taille, historique) est dans `montage.rs`, sans
//! rien de propre aux GIF : l'éditeur vidéo le reprendra. Ici : la lecture du GIF, l'affichage et
//! l'écriture du résultat.
//!
//! Le GIF est lu une fois en entier (images brutes, petites pour un GIF enregistré par Shirokap), avec
//! quelques images complètes mises de côté à intervalle régulier : afficher n'importe quel moment ne
//! demande de recomposer que quelques images. À l'enregistrement, chaque image du montage est
//! recomposée, recadrée, redimensionnée, puis écrite (seules les parties qui changent, comme à
//! l'enregistrement d'un GIF).
use crate::common::*;
use crate::editor::Exit;
use crate::gallery::form::{accent_pill, ghost, pill, split_row};
use crate::gallery::ui_kit::{accent_of, close_dropdown, confirm_dialog, contained, contrast, dropdown, menu_item};
use crate::i18n::*;
use crate::icons;
use crate::annot::ShapeKind;
use crate::montage::{Edit, History, Note, OutFrame, SPEED_MAX, SPEED_MIN};
use eframe::egui::{self, pos2, vec2, Align2, Color32, CursorIcon, FontId, Key, Pos2, Rect, Sense, Stroke};
use gif::DisposalMethod;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};

mod notes;
use notes::{ATool, NDrag, Typing, LANES_SHOWN};

/// Une image du GIF telle qu'elle est stockée : les pixels d'un rectangle (indices dans une palette),
/// gardés compressés comme dans le fichier et décompressés seulement pour être affichés. En mémoire,
/// un GIF pèse ainsi à peu près le poids de son fichier, au lieu de 5 à 10 fois plus.
struct Raw {
    left: usize,
    top: usize,
    w: usize,
    h: usize,
    lzw: Vec<u8>, // données LZW, précédées de la taille de code minimale
    interlaced: bool,
    pal: Option<Vec<u8>>,
    transp: Option<u8>,
    dispose: DisposalMethod,
}

impl Raw {
    /// Les indices de palette du rectangle, ligne après ligne (remises dans l'ordre si le GIF est
    /// entrelacé). Un GIF abîmé garde ce qui a pu être lu ; le reste est transparent.
    fn pixels(&self) -> Vec<u8> {
        let n = self.w * self.h;
        let mut out = Vec::with_capacity(n);
        if let Some((&size, data)) = self.lzw.split_first() {
            if (2..=11).contains(&size) {
                let mut dec = weezl::decode::Decoder::new(weezl::BitOrder::Lsb, size);
                let _ = dec.into_vec(&mut out).decode(data);
            }
        }
        out.resize(n, self.transp.unwrap_or(0));
        if !self.interlaced || self.h < 2 {
            return out;
        }
        // entrelacé : les lignes arrivent par passes (toutes les 8 depuis 0, toutes les 8 depuis 4,
        // toutes les 4 depuis 2, toutes les 2 depuis 1)
        let mut rows = vec![0u8; n];
        let mut src = 0;
        for (first, step) in [(0, 8), (4, 8), (2, 4), (1, 2)] {
            for y in (first..self.h).step_by(step) {
                rows[y * self.w..(y + 1) * self.w].copy_from_slice(&out[src * self.w..(src + 1) * self.w]);
                src += 1;
            }
        }
        rows
    }
}

/// L'écran du GIF après une image : ce qu'on voit, et ce qu'il faudra effacer avant la suivante.
#[derive(Clone)]
struct State {
    canvas: Vec<u8>, // RGBA
    pending: Option<((usize, usize, usize, usize), DisposalMethod)>,
    saved: Option<Vec<u8>>, // pour « revenir à l'image d'avant »
}

struct Anim {
    w: usize,
    h: usize,
    global: Option<Vec<u8>>,
    frames: Vec<Raw>,
    start: Vec<u32>, // début de chaque image (ms)
    delay: Vec<u32>, // durée de chaque image (ms)
    total: u32,
    marks: Vec<(usize, State)>, // images complètes mises de côté
}

impl Anim {
    /// Lit tout le GIF. Refuse un GIF trop lourd pour être modifié ici.
    fn load(path: &Path) -> Result<Anim, String> {
        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let mut opts = gif::DecodeOptions::new();
        opts.skip_frame_decoding(true); // les images restent compressées (voir `Raw`)
        let mut dec = opts.read_info(std::io::BufReader::new(file)).map_err(|e| e.to_string())?;
        let (w, h) = (dec.width() as usize, dec.height() as usize);
        if w * h > 50_000_000 {
            return Err("too big".into());
        }
        let global = dec.global_palette().map(|p| p.to_vec());
        let (mut frames, mut start, mut delay) = (Vec::new(), Vec::new(), Vec::new());
        let (mut t, mut bytes) = (0u32, 0usize);
        while let Some(f) = dec.read_next_frame().map_err(|e| e.to_string())? {
            bytes += f.buffer.len();
            if bytes > 400_000_000 {
                return Err("too big".into());
            }
            // comme les navigateurs : une durée de 0 ou 1 centième vaut 100 ms
            let d = if f.delay < 2 { 100 } else { f.delay as u32 * 10 };
            start.push(t);
            delay.push(d);
            t += d;
            frames.push(Raw {
                left: f.left as usize,
                top: f.top as usize,
                w: f.width as usize,
                h: f.height as usize,
                lzw: f.buffer.to_vec(),
                interlaced: f.interlaced,
                pal: f.palette.clone(),
                transp: f.transparent,
                dispose: f.dispose,
            });
        }
        if frames.is_empty() {
            return Err("no frame".into());
        }
        let mut a = Anim { w, h, global, frames, start, delay, total: t, marks: Vec::new() };
        // une image complète mise de côté toutes les `every` images, sans dépasser ~96 Mo
        let n = a.frames.len();
        let every = ((n * w * h * 4) / 96_000_000 + 1).max(1);
        let mut st = a.blank();
        let mut marks = Vec::new();
        for k in 0..n {
            a.step(&mut st, k);
            if k % every == 0 {
                marks.push((k, st.clone()));
            }
        }
        a.marks = marks;
        Ok(a)
    }

    fn blank(&self) -> State {
        State { canvas: vec![0; self.w * self.h * 4], pending: None, saved: None }
    }

    /// Dessine l'image `k` sur l'écran qui montre l'image `k - 1`.
    fn step(&self, st: &mut State, k: usize) {
        let w = self.w;
        if let Some(((l, t, rw, rh), d)) = st.pending.take() {
            match d {
                DisposalMethod::Background => {
                    for y in t..(t + rh).min(self.h) {
                        for x in l..(l + rw).min(w) {
                            st.canvas[(y * w + x) * 4..(y * w + x) * 4 + 4].fill(0);
                        }
                    }
                }
                DisposalMethod::Previous => {
                    if let Some(s) = st.saved.take() {
                        st.canvas = s;
                    }
                }
                _ => {}
            }
        }
        let f = &self.frames[k];
        if f.dispose == DisposalMethod::Previous {
            st.saved = Some(st.canvas.clone());
        }
        let pal = f.pal.as_deref().or(self.global.as_deref()).unwrap_or(&[]);
        let idx = f.pixels();
        for row in 0..f.h {
            let y = f.top + row;
            if y >= self.h {
                break;
            }
            for col in 0..f.w {
                let x = f.left + col;
                if x >= w {
                    break;
                }
                let i = idx[row * f.w + col];
                if Some(i) == f.transp {
                    continue;
                }
                let c = i as usize * 3;
                if c + 2 < pal.len() {
                    let o = (y * w + x) * 4;
                    st.canvas[o..o + 4].copy_from_slice(&[pal[c], pal[c + 1], pal[c + 2], 255]);
                }
            }
        }
        st.pending = Some(((f.left, f.top, f.w, f.h), f.dispose));
    }

    /// L'écran à l'image `k`, recomposé depuis l'image complète la plus proche avant elle.
    fn state_at(&self, k: usize) -> State {
        let i = self.marks.partition_point(|m| m.0 <= k).saturating_sub(1);
        let (from, mut st) = match self.marks.get(i) {
            Some((m, s)) => (*m + 1, s.clone()),
            None => (0, self.blank()),
        };
        for j in from..=k {
            self.step(&mut st, j);
        }
        st
    }


    /// L'image `canvas` (de la taille du GIF, au temps `t` de la source) avec les annotations visibles
    /// à ce moment, recadrée et redimensionnée comme le veut le montage.
    fn output(&self, canvas: &[u8], edit: &Edit, t: u32) -> image::RgbaImage {
        let mut full = image::RgbaImage::from_raw(self.w as u32, self.h as u32, canvas.to_vec()).unwrap_or_default();
        let none = image::RgbaImage::new(0, 0); // (la gomme n'existe pas ici)
        for n in edit.notes_at(t) {
            crate::annot::apply(&mut full, &none, &n.op);
        }
        let img = match edit.crop {
            Some([x, y, w, h]) => image::imageops::crop_imm(&full, x, y, w, h).to_image(),
            None => full,
        };
        let (ow, oh) = edit.out_size(self.w as u32, self.h as u32);
        if (ow, oh) == img.dimensions() {
            img
        } else {
            image::imageops::resize(&img, ow, oh, image::imageops::FilterType::Triangle)
        }
    }

    /// Écrit le montage en GIF dans `out`. `stop` : abandonner (estimation dépassée). Renvoie la sortie et
    /// la première image (pour la miniature).
    fn render<W: std::io::Write>(&self, edit: &Edit, out: W, stop: &dyn Fn() -> bool) -> Result<(W, image::RgbaImage), String> {
        let frames = edit.frames(&self.start, &self.delay);
        let (ow, oh) = edit.out_size(self.w as u32, self.h as u32);
        let mut gw = crate::gif::GifWriter::to(out, ow, oh)?;
        let mut st: Option<(usize, State)> = None;
        let mut first: Option<image::RgbaImage> = None;
        let mut last_t: Option<f64> = None;
        for f in &frames {
            if stop() {
                return Err("stopped".into());
            }
            // l'écran de l'image : à la suite de la précédente si possible, sinon recomposé
            let state = match st.take() {
                Some((k, mut s)) if k + 1 == f.src => {
                    self.step(&mut s, f.src);
                    s
                }
                Some((k, s)) if k == f.src => s,
                _ => self.state_at(f.src),
            };
            let t = f.at as f64 / 1000.0 / edit.speed as f64;
            // très accéléré : deux images à moins de 2 centièmes, la seconde est sautée (un GIF ne sait pas
            // aller plus vite)
            if last_t.is_none_or(|l| t - l >= 0.02) {
                let img = self.output(&state.canvas, edit, self.start[f.src]);
                if first.is_none() {
                    first = Some(img.clone());
                }
                gw.push(t, img.into_raw())?;
                last_t = Some(t);
            }
            st = Some((f.src, state));
        }
        let first = first.ok_or("no frame")?;
        let out = gw.finish(edit.len() as f64 / 1000.0 / edit.speed as f64)?;
        Ok((out, first))
    }
}

/// Compte les octets écrits : le poids du GIF sans l'écrire nulle part.
struct Count(u64);
impl std::io::Write for Count {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0 += b.len() as u64;
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Boutons de lecture sous le GIF.
#[derive(Clone, Copy, PartialEq)]
enum Go {
    Start,
    Prev,
    Play,
    Next,
    End,
}

/// Recadrage en cours : le rectangle (pixels de la source) et la poignée tenue.
struct Cropping {
    rect: [f32; 4], // x, y, largeur, hauteur
    grab: Option<(u8, Pos2, [f32; 4])>, // poignée (0 déplacer, 1..=8 bords et coins), souris et rectangle au départ
}

/// Ce que fait le bouton de la souris enfoncé sur la frise.
enum Drag {
    /// déplacer la tête de lecture
    Seek,
    /// tirer un bord du morceau (le gauche si vrai) ; le montage d'avant, pour annuler le glisser en une fois
    Edge(usize, bool, Edit),
    /// la barre d'une annotation sous la frise : la déplacer (0), tirer son début (1) ou sa fin (2) ;
    /// où on l'a attrapée (ms depuis son début) et le montage d'avant
    Bar(usize, u8, f32, Edit),
}

pub struct GifEdit {
    path: PathBuf,
    loading: Option<mpsc::Receiver<Result<Anim, String>>>,
    anim: Option<Arc<Anim>>,
    error: Option<String>,
    // montage
    edit: Edit,
    hist: History,
    frames: Vec<OutFrame>,
    frames_of: Option<Edit>,
    cur: usize,         // image de la source sous la tête de lecture (gardée ou dans un passage enlevé)
    sel: Option<usize>, // morceau choisi : ses poignées sont affichées
    playing: bool,
    next_at: Instant,
    // affichage
    tex: Option<egui::TextureHandle>,
    shown: Option<(usize, State)>, // image de la source affichée, et son écran
    thumbs: HashMap<usize, egui::TextureHandle>,
    thumbs_for: Option<[u32; 4]>, // recadrage des miniatures en cache
    view: (f32, f32),             // partie de la frise visible : début et longueur (ms de la source)
    drag: Option<Drag>,
    cropping: Option<Cropping>,
    tex_key: Option<(usize, Vec<Note>)>, // ce que montre la texture : image de la source, annotations dessinées dessus
    // annotations
    annot: bool, // mode « Annoter » : la barre du haut montre les outils de dessin
    tool: ATool,
    shape: ShapeKind,
    col: [u8; 3],
    width: f32,
    tsize: f32,
    nsel: Option<usize>, // annotation choisie
    ndrag: Option<NDrag>,
    typing: Option<Typing>,
    lane_scroll: usize, // première ligne visible des barres d'annotations
    // poids
    orig: u64,
    est: Option<u64>,
    est_for: Option<Edit>,
    est_due: Option<(Edit, Instant)>, // montage en attente de calcul, et quand le lancer
    est_rx: Option<mpsc::Receiver<Option<u64>>>,
    est_gen: Arc<AtomicU64>,
    auto_est: bool, // poids estimé recalculé à chaque changement (réglage) ; sinon bouton « Calculer »
    est_ask: bool,  // « Calculer » vient d'être cliqué
    // enregistrement
    confirm: bool,
    close_ask: bool, // confirmation avant de fermer sans enregistrer
    saving: Option<mpsc::Receiver<Result<PathBuf, String>>>,
}

/// « 0:01.40 »
fn fmt(ms: u32) -> String {
    format!("{}:{:05.2}", ms / 60000, (ms % 60000) as f32 / 1000.0)
}

impl GifEdit {
    pub fn open(path: &Path) -> Option<GifEdit> {
        if !is_gif(path) || !path.exists() {
            return None;
        }
        let (tx, rx) = mpsc::channel();
        let p = path.to_path_buf();
        std::thread::spawn(move || {
            let _ = tx.send(Anim::load(&p));
        });
        Some(GifEdit {
            path: path.to_path_buf(),
            loading: Some(rx),
            anim: None,
            error: None,
            edit: Edit::new(0),
            hist: History::default(),
            frames: Vec::new(),
            frames_of: None,
            cur: 0,
            sel: None,
            playing: false,
            next_at: Instant::now(),
            tex: None,
            shown: None,
            thumbs: HashMap::new(),
            thumbs_for: None,
            view: (0.0, 1.0),
            drag: None,
            tex_key: None,
            annot: false,
            tool: ATool::Shape,
            shape: ShapeKind::Arrow,
            col: [239, 68, 68],
            width: 4.0,
            tsize: 24.0,
            nsel: None,
            ndrag: None,
            typing: None,
            lane_scroll: 0,
            cropping: None,
            orig: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
            est: None,
            est_for: None,
            est_due: None,
            est_rx: None,
            est_gen: Arc::new(AtomicU64::new(0)),
            auto_est: true, // suivi du réglage par la galerie (`set_auto_estimate`)
            est_ask: false,
            confirm: false,
            close_ask: false,
            saving: None,
        })
    }

    /// Réglage « Poids estimé automatique », donné par la galerie à chaque image (il peut changer
    /// pendant que l'éditeur est ouvert).
    pub fn set_auto_estimate(&mut self, on: bool) {
        self.auto_est = on;
    }

    /// Des changements pas encore enregistrés ?
    fn dirty(&self) -> bool {
        self.typing.is_some() || self.anim.as_ref().is_some_and(|an| !self.edit.is_identity(an.total))
    }

    /// Change le montage (annulable). `kind` regroupe les petits changements qui se suivent.
    fn change(&mut self, e: Edit, kind: &'static str) {
        if e != self.edit {
            self.hist.commit(&self.edit, kind);
            self.edit = e;
        }
    }

    /// Images du montage, recalculées quand il change.
    fn refresh_frames(&mut self, an: &Anim) {
        if self.frames_of.as_ref() != Some(&self.edit) {
            self.frames = self.edit.frames(&an.start, &an.delay);
            self.frames_of = Some(self.edit.clone());
        }
        if self.sel.is_some_and(|s| s >= self.edit.pieces.len()) {
            self.sel = None;
        }
        if self.nsel.is_some_and(|s| s >= self.edit.notes.len()) {
            self.nsel = None;
        }
        // un seul morceau : ses poignées restent visibles (rogner le début ou la fin tout de suite)
        if self.edit.pieces.len() == 1 && self.drag.is_none() {
            self.sel = Some(0);
        }
    }

    /// Place de l'image `src` de la source dans le montage, si elle est gardée.
    fn pos_of(&self, src: usize) -> Option<usize> {
        self.frames.binary_search_by_key(&src, |f| f.src).ok()
    }

    /// Place dans le montage de la première image gardée à partir de `src` (la première du montage s'il
    /// n'y en a plus après).
    fn next_kept(&self, src: usize) -> usize {
        let i = self.frames.partition_point(|f| f.src < src);
        if i < self.frames.len() {
            i
        } else {
            0
        }
    }

    /// Met la texture à jour si l'image affichée a changé.
    /// `skip` : l'annotation qu'on est en train de modifier, dessinée à part par-dessus l'image.
    fn show(&mut self, ctx: &egui::Context, an: &Anim, skip: Option<usize>) {
        let src = self.cur.min(an.start.len() - 1);
        if !self.shown.as_ref().is_some_and(|s| s.0 == src) {
            let st = match self.shown.take() {
                Some((k, mut st)) if k + 1 == src => {
                    an.step(&mut st, src); // image suivante (lecture) : rien à recomposer
                    st
                }
                _ => an.state_at(src),
            };
            self.shown = Some((src, st));
        }
        // les annotations visibles à cette image, dessinées sur les pixels comme dans le fichier final
        let t = an.start[src];
        let active: Vec<Note> = self.edit.notes.iter().enumerate().filter(|(i, n)| Some(*i) != skip && n.from <= t && t < n.to).map(|(_, n)| n.clone()).collect();
        let key = (src, active);
        if self.tex.is_some() && self.tex_key.as_ref() == Some(&key) {
            return;
        }
        let Some((_, st)) = &self.shown else { return };
        let img = if key.1.is_empty() {
            egui::ColorImage::from_rgba_unmultiplied([an.w, an.h], &st.canvas)
        } else {
            let mut im = image::RgbaImage::from_raw(an.w as u32, an.h as u32, st.canvas.clone()).unwrap_or_default();
            let none = image::RgbaImage::new(0, 0);
            for n in &key.1 {
                crate::annot::apply(&mut im, &none, &n.op);
            }
            egui::ColorImage::from_rgba_unmultiplied([an.w, an.h], im.as_raw())
        };
        match &mut self.tex {
            Some(t) => t.set(img, egui::TextureOptions::LINEAR),
            None => self.tex = Some(ctx.load_texture("gif_edit", img, egui::TextureOptions::LINEAR)),
        }
        self.tex_key = Some(key);
    }

    /// Miniature d'une image de la source pour la frise (recadrée comme le montage), en cache.
    fn thumb(&mut self, ctx: &egui::Context, an: &Anim, src: usize, h: u32, budget: &mut u32) -> Option<egui::TextureId> {
        if self.thumbs_for != self.edit.crop {
            self.thumbs.clear();
            self.thumbs_for = self.edit.crop;
        }
        if let Some(t) = self.thumbs.get(&src) {
            return Some(t.id());
        }
        if *budget == 0 {
            return None;
        }
        *budget -= 1;
        if self.thumbs.len() > 600 {
            self.thumbs.clear();
        }
        let st = an.state_at(src);
        let full = image::RgbaImage::from_raw(an.w as u32, an.h as u32, st.canvas).unwrap_or_default();
        let img = match self.edit.crop {
            Some([x, y, w, h]) => image::imageops::crop_imm(&full, x, y, w, h).to_image(),
            None => full,
        };
        let w = ((img.width() as f32 / img.height().max(1) as f32) * h as f32).round().max(1.0) as u32;
        let small = image::imageops::thumbnail(&img, w, h);
        let ci = egui::ColorImage::from_rgba_unmultiplied([small.width() as usize, small.height() as usize], small.as_raw());
        let t = ctx.load_texture(format!("gif_thumb_{src}"), ci, egui::TextureOptions::LINEAR);
        let id = t.id();
        self.thumbs.insert(src, t);
        Some(id)
    }

    /// Chemin de la copie : « nom_edit.gif » (puis _edit2…), comme l'éditeur d'annotations.
    fn copy_path(&self) -> PathBuf {
        let stem = self.path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let mut p = self.path.with_file_name(format!("{stem}_edit.gif"));
        let mut n = 2;
        while p.exists() {
            p = self.path.with_file_name(format!("{stem}_edit{n}.gif"));
            n += 1;
        }
        p
    }

    fn save(&mut self, replace: bool) {
        let Some(an) = self.anim.clone() else { return };
        let edit = self.edit.clone();
        let target = if replace { self.path.clone() } else { self.copy_path() };
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            // écrit à côté, puis remplace : l'original reste intact si quelque chose échoue
            let tmp = target.with_extension("gif.part");
            let r = (|| -> Result<PathBuf, String> {
                let file = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
                let (_, first) = an.render(&edit, std::io::BufWriter::new(file), &|| false)?;
                std::fs::rename(&tmp, &target).map_err(|e| e.to_string())?;
                make_thumb(&first, &thumb_path(&target));
                Ok(target.clone())
            })();
            if r.is_err() {
                let _ = std::fs::remove_file(&tmp);
            }
            let _ = tx.send(r);
        });
        self.playing = false;
        self.saving = Some(rx);
    }

    /// Poids estimé du résultat : calculé dans un fil à part, un instant après le dernier changement
    /// (un calcul en cours est abandonné si le montage change encore). Avec le réglage « à la demande »,
    /// seulement quand on clique sur « Calculer ».
    fn estimate(&mut self, ctx: &egui::Context, an: &Arc<Anim>) {
        if let Some(rx) = &self.est_rx {
            match rx.try_recv() {
                Ok(r) => {
                    self.est = r;
                    self.est_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(100)),
                Err(mpsc::TryRecvError::Disconnected) => self.est_rx = None,
            }
        }
        if self.est_for.as_ref() == Some(&self.edit) {
            return;
        }
        if self.edit.is_identity(an.total) {
            // rien de changé : c'est le fichier d'origine
            self.est_gen.fetch_add(1, Ordering::AcqRel);
            self.est = Some(self.orig);
            self.est_for = Some(self.edit.clone());
            self.est_rx = None;
            self.est_due = None;
            return;
        }
        if self.est_ask {
            self.est_ask = false;
            self.est_due = Some((self.edit.clone(), Instant::now())); // tout de suite
        } else if !self.auto_est {
            // à la demande : rien ne tourne tant qu'on n'a pas cliqué sur « Calculer »
            if self.est.is_some() || self.est_rx.is_some() || self.est_due.is_some() {
                self.est_gen.fetch_add(1, Ordering::AcqRel);
                (self.est, self.est_rx, self.est_due) = (None, None, None);
            }
            return;
        }
        if self.est_due.as_ref().is_none_or(|(e, _)| *e != self.edit) {
            // nouveau changement : l'ancien calcul s'arrête, le nouveau attend que ça se calme
            self.est_gen.fetch_add(1, Ordering::AcqRel);
            self.est = None;
            self.est_rx = None;
            self.est_due = Some((self.edit.clone(), Instant::now() + Duration::from_millis(400)));
        }
        let due = self.est_due.as_ref().map(|d| d.1).unwrap_or_else(Instant::now);
        if Instant::now() < due {
            ctx.request_repaint_after(due - Instant::now());
            return;
        }
        self.est_due = None;
        self.est_for = Some(self.edit.clone());
        let gen = self.est_gen.fetch_add(1, Ordering::AcqRel) + 1;
        let (an, edit, flag) = (an.clone(), self.edit.clone(), self.est_gen.clone());
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let r = an.render(&edit, Count(0), &|| flag.load(Ordering::Acquire) != gen).ok().map(|(c, _)| c.0);
            let _ = tx.send(r);
        });
        self.est_rx = Some(rx);
    }

    fn toggle_play(&mut self) {
        self.playing = !self.playing && !self.frames.is_empty();
        if self.playing {
            // dans un passage enlevé : à l'image gardée suivante ; sur la dernière : au début
            let p = match self.pos_of(self.cur) {
                Some(p) if p + 1 < self.frames.len() => p,
                Some(_) => 0,
                None => self.next_kept(self.cur),
            };
            self.cur = self.frames[p].src;
            self.next_at = Instant::now() + self.dur(p);
        }
    }

    /// Image suivante de la lecture (les passages enlevés sont sautés, le montage tourne en boucle).
    fn play_step(&mut self) {
        let p = self.pos_of(self.cur).map(|p| p + 1).unwrap_or_else(|| self.next_kept(self.cur));
        let p = if p >= self.frames.len() { 0 } else { p };
        self.cur = self.frames[p].src;
        self.next_at = Instant::now() + self.dur(p);
    }

    /// Durée d'affichage d'une image du montage, vitesse comprise.
    fn dur(&self, i: usize) -> Duration {
        let ms = self.frames.get(i).map(|f| f.dur).unwrap_or(100) as f32 / self.edit.speed;
        Duration::from_millis(ms.max(10.0) as u64)
    }

    /// Couper à la tête de lecture ; le morceau qui commence là est choisi (Suppr l'enlève aussitôt).
    fn split(&mut self, an: &Anim) {
        let t = an.start[self.cur.min(an.start.len() - 1)];
        if let Some(e) = self.edit.split(t) {
            self.change(e, "split");
            self.sel = self.edit.piece_at(t);
        }
    }

    /// Enlever le morceau choisi.
    fn delete(&mut self) {
        let Some(i) = self.sel else { return };
        if let Some(e) = self.edit.delete(i) {
            self.change(e, "delete");
            self.sel = None;
        }
    }

    fn undo(&mut self) {
        if self.hist.undo(&mut self.edit) {
            self.sel = None;
            self.cropping = None;
            (self.ndrag, self.typing) = (None, None);
        }
    }

    fn redo(&mut self) {
        if self.hist.redo(&mut self.edit) {
            self.sel = None;
            self.cropping = None;
            (self.ndrag, self.typing) = (None, None);
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) -> Exit {
        let ctx = ui.ctx().clone();
        let mut exit = Exit::None;
        // fond de l'éditeur, sous tout le reste : un clic qui ne touche rien d'autre ne choisit plus rien
        let backdrop = ui.interact(ui.max_rect(), ui.id().with("gifedit_backdrop"), Sense::click());
        // chargement terminé ?
        if let Some(rx) = &self.loading {
            match rx.try_recv() {
                Ok(Ok(an)) => {
                    self.edit = Edit::new(an.total);
                    self.tsize = (an.w as f32 / 30.0).clamp(14.0, 90.0).round();
                    self.view = (0.0, an.total.max(1) as f32);
                    self.anim = Some(Arc::new(an));
                    self.loading = None;
                }
                Ok(Err(e)) => {
                    log(&format!("GIF editor: cannot read {}: {e}", self.path.display()));
                    self.error = Some(if e == "too big" { tr("Ce GIF est trop lourd pour être modifié ici.").to_string() } else { tr("Impossible de lire ce GIF.").to_string() });
                    self.loading = None;
                }
                Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(50)),
                Err(mpsc::TryRecvError::Disconnected) => self.loading = None,
            }
        }
        // enregistrement terminé ?
        if let Some(rx) = &self.saving {
            match rx.try_recv() {
                Ok(Ok(p)) => return Exit::Saved(p),
                Ok(Err(e)) => {
                    log(&format!("GIF editor: save failed: {e}"));
                    self.error = Some(tr("Échec de l'enregistrement du GIF (voir le journal)").to_string());
                    self.saving = None;
                }
                Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(50)),
                Err(mpsc::TryRecvError::Disconnected) => self.saving = None,
            }
        }
        let busy = self.saving.is_some();
        let ready = self.anim.is_some() && !busy;
        if let Some(an) = self.anim.clone() {
            self.refresh_frames(&an);
            self.estimate(&ctx, &an);
        }

        // ---------- barre du haut : outils … Enregistrer ----------
        let (mut save, mut confirm) = (None, false);
        let (mut do_delete, mut do_undo, mut do_redo, mut do_crop) = (false, false, false, false);
        let (w, h) = self.anim.as_ref().map(|a| (a.w as u32, a.h as u32)).unwrap_or((1, 1));
        let tools = ready && self.cropping.is_none();
        let (can_undo, can_redo) = (self.hist.can_undo(), self.hist.can_redo());
        let annot = self.annot;
        contained(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 8.0);
            // une mémoire de largeur par mode : la barre du montage et celle des annotations n'ont pas la
            // même longueur
            split_row(
                ui,
                if annot { "gifedit_bar_annot" } else { "gifedit_bar" },
                |ui| {
                    // en mode Annoter, « Terminé » prend la place de « Fermer » (barre sur une seule ligne)
                    if self.annot {
                        ui.add_enabled_ui(tools, |ui| self.annot_tools(ui));
                        return;
                    }
                    if ghost(ui, icons::BACK, tr("← Fermer").trim_start_matches("← ")).clicked() {
                        // des changements pas encore enregistrés : on demande d'abord
                        if self.dirty() {
                            self.close_ask = true;
                        } else {
                            exit = Exit::Close;
                        }
                    }
                    ui.add_enabled_ui(tools, |ui| {
                        let can_del = self.sel.is_some() && self.edit.pieces.len() > 1;
                        let tip = if can_del { tr("Enlever le morceau choisi : le reste se recolle (Suppr)") } else { tr("Choisis d'abord un morceau sur la frise") };
                        do_delete = ui.add_enabled_ui(can_del, |ui| pill(ui, icons::TRASH, tr("Supprimer"))).inner.on_hover_text(tip).on_disabled_hover_text(tip).clicked();
                        // vitesse : curseur et valeur précise
                        let sp = format!("{}  {} ×{}", icons::SPEED, tr("Vitesse"), trim_num(self.edit.speed));
                        dropdown(ui, &sp, self.edit.speed != 1.0, |ui| {
                            ui.set_min_width(260.0);
                            let mut v = self.edit.speed;
                            ui.horizontal(|ui| {
                                ui.add(egui::Slider::new(&mut v, SPEED_MIN..=SPEED_MAX).logarithmic(true).show_value(false));
                                ui.add(egui::DragValue::new(&mut v).range(SPEED_MIN..=SPEED_MAX).speed(0.01).fixed_decimals(2).prefix("×"));
                            });
                            if ui.add_enabled(v != 1.0, egui::Button::new("×1")).on_hover_text(tr("Vitesse normale")).clicked() {
                                v = 1.0;
                            }
                            if (v - self.edit.speed).abs() > 1e-4 {
                                let mut e = self.edit.clone();
                                e.speed = (v * 100.0).round() / 100.0;
                                self.change(e, "speed");
                            }
                        });
                        do_crop = pill(ui, icons::CROP, tr("Recadrer")).on_hover_text(tr("Garder seulement une partie de l'image")).clicked();
                        // taille : pourcentages ou largeur en pixels (jamais plus grand que l'image recadrée)
                        let (ow, oh) = self.edit.out_size(w, h);
                        let pct = (self.edit.scale * 100.0).round() as u32;
                        let label = if [100, 75, 50, 25].contains(&pct) && (self.edit.scale * 100.0 - pct as f32).abs() < 0.01 {
                            format!("{}  {} {pct} %", icons::RESIZE, tr("Taille"))
                        } else {
                            format!("{}  {} {ow} × {oh}", icons::RESIZE, tr("Taille"))
                        };
                        dropdown(ui, &label, self.edit.scale != 1.0, |ui| {
                            ui.set_min_width(260.0);
                            let [_, _, cw, ch] = self.edit.crop.unwrap_or([0, 0, w, h]);
                            let mut scale = self.edit.scale;
                            ui.horizontal(|ui| {
                                for p in [100u32, 75, 50, 25] {
                                    let on = (scale * 100.0 - p as f32).abs() < 0.01;
                                    if ui.selectable_label(on, format!("{p} %")).clicked() {
                                        scale = p as f32 / 100.0;
                                    }
                                }
                            });
                            ui.horizontal(|ui| {
                                let mut px = ((cw as f32 * scale).round() as u32).max(1);
                                ui.label(tr("Largeur"));
                                if ui.add(egui::DragValue::new(&mut px).range(8..=cw.max(8)).suffix(" px")).changed() {
                                    scale = px as f32 / cw.max(1) as f32;
                                }
                                ui.label(egui::RichText::new(format!("× {} px", ((ch as f32 * scale).round() as u32).max(1))).color(ui.visuals().weak_text_color()));
                            });
                            if (scale - self.edit.scale).abs() > 1e-5 {
                                let mut e = self.edit.clone();
                                e.scale = scale.clamp(0.01, 1.0);
                                self.change(e, "scale");
                            }
                        });
                        if pill(ui, icons::ANNOTATE, tr("Annoter")).on_hover_text(tr("Texte, flèches, formes, flou… sur tout le GIF ou un passage")).clicked() {
                            self.annot = true;
                            self.playing = false;
                        }
                    });
                },
                |ui| {
                    ui.add_enabled_ui(tools, |ui| {
                        // comme l'éditeur d'annotations : annuler et rétablir à droite, avant Enregistrer
                        do_undo = ui.add_enabled_ui(can_undo, |ui| pill(ui, "", icons::UNDO)).inner.on_hover_text(tr("Annuler (Ctrl+Z)")).clicked();
                        do_redo = ui.add_enabled_ui(can_redo, |ui| pill(ui, "", icons::REDO)).inner.on_hover_text(tr("Rétablir (Ctrl+Y)")).clicked();
                        if accent_pill(ui, icons::SAVE, tr("Enregistrer")).on_hover_text(tr("Enregistre une copie modifiée (l'original est conservé)")).clicked() {
                            save = Some(false);
                        }
                        // « Plus » en icône seule : la barre tient sur une ligne avec « Annoter »
                        dropdown(ui, icons::MORE, false, |ui| {
                            if menu_item(ui, icons::REPLACE, tr("Remplacer l'original"), false, "").clicked() {
                                confirm = true;
                                close_dropdown(ui);
                            }
                        });
                    });
                },
            );
        });
        if confirm {
            self.confirm = true;
        }
        if self.close_ask {
            let lines = [tr("Les modifications pas encore enregistrées seront perdues."), tr("Pour les garder, utilise d'abord « Enregistrer ».")];
            match confirm_dialog(&ctx, "gifedit_close", icons::ALERT, tr("Fermer sans enregistrer ?"), &lines, tr("Fermer sans enregistrer"), false) {
                Some(true) => {
                    self.close_ask = false;
                    exit = Exit::Close;
                }
                Some(false) => self.close_ask = false,
                None => {}
            }
        }
        if self.confirm {
            let lines = [tr("Le GIF d'origine sera remplacé par la version modifiée."), tr("C'est définitif. Pour garder l'original, utilise plutôt « Enregistrer ».")];
            match confirm_dialog(&ctx, "gifedit_replace", icons::REPLACE, tr("Remplacer l'original ?"), &lines, tr("Remplacer"), false) {
                Some(true) => {
                    self.confirm = false;
                    save = Some(true);
                }
                Some(false) => self.confirm = false,
                None => {}
            }
        }
        if let Some(r) = save {
            self.save(r);
        }

        let Some(an) = self.anim.clone() else {
            // chargement, ou GIF illisible
            let (area, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
            let msg = self.error.clone().unwrap_or_else(|| tr("Chargement du GIF…").to_string());
            ui.painter().text(area.center(), Align2::CENTER_CENTER, msg, FontId::proportional(15.0), ui.visuals().weak_text_color());
            return exit;
        };
        if do_delete {
            self.delete();
        }
        if do_undo {
            self.undo();
        }
        if do_redo {
            self.redo();
        }
        if do_crop {
            self.playing = false;
            let [x, y, cw, ch] = self.edit.crop.unwrap_or([0, 0, w, h]);
            self.cropping = Some(Cropping { rect: [x as f32, y as f32, cw as f32, ch as f32], grab: None });
        }
        self.refresh_frames(&an);
        let n = self.frames.len();
        let n_src = an.start.len();
        let (first, last) = (self.frames.first().map(|f| f.src).unwrap_or(0), self.frames.last().map(|f| f.src).unwrap_or(0));

        // lecture en boucle du montage
        if self.playing && Instant::now() >= self.next_at {
            self.play_step();
        }
        if self.playing {
            ctx.request_repaint_after(self.next_at.saturating_duration_since(Instant::now()));
        }

        // clavier, façon logiciel de montage
        if ready && !ctx.wants_keyboard_input() && !self.confirm && !self.close_ask {
            let k = |key: Key| ui.input(|i| i.key_pressed(key));
            let (cmd, shift) = ui.input(|i| (i.modifiers.command, i.modifiers.shift));
            if self.cropping.is_some() {
                if k(Key::Enter) {
                    self.apply_crop(w, h);
                } else if k(Key::Escape) {
                    self.cropping = None;
                }
            } else {
                if k(Key::Space) {
                    self.toggle_play();
                }
                // ← → : image par image dans toute la source ; Début / Fin : première et dernière image gardées
                if k(Key::ArrowLeft) || k(Key::ArrowRight) || k(Key::Home) || k(Key::End) {
                    self.playing = false;
                    self.cur = if k(Key::Home) {
                        first
                    } else if k(Key::End) {
                        last
                    } else if k(Key::ArrowLeft) {
                        self.cur.saturating_sub(1)
                    } else {
                        (self.cur + 1).min(n_src - 1)
                    };
                }
                // + et − : zoom de la frise autour de la tête de lecture
                let z = if k(Key::Plus) || k(Key::Equals) { 1.5 } else if k(Key::Minus) { 1.0 / 1.5 } else { 1.0 };
                if z != 1.0 {
                    let at = an.start[self.cur] as f32;
                    let frac = ((at - self.view.0) / self.view.1).clamp(0.0, 1.0);
                    self.zoom_view(&an, z, at, frac);
                }
                if k(Key::S) && !cmd {
                    self.split(&an);
                }
                if k(Key::Delete) || k(Key::Backspace) {
                    if self.annot {
                        self.delete_note();
                    } else {
                        self.delete();
                    }
                }
                if cmd && k(Key::Z) {
                    if shift {
                        self.redo();
                    } else {
                        self.undo();
                    }
                }
                if cmd && k(Key::Y) {
                    self.redo();
                }
                if k(Key::Escape) {
                    // en mode Annoter : d'abord ne plus rien choisir, puis revenir au montage
                    if self.annot && self.nsel.is_none() {
                        self.leave_annot();
                    }
                    self.nsel = None;
                    self.sel = None;
                }
            }
        }
        self.refresh_frames(&an);

        // ---------- image ----------
        // boutons de lecture, ligne d'infos, frise et barres des annotations (et leurs espacements)
        let bottom = 256.0 + self.lanes_height();
        let avail = ui.available_size();
        let sense = if self.annot && self.cropping.is_none() { Sense::click_and_drag() } else { Sense::hover() };
        let (area, aresp) = ui.allocate_exact_size(vec2(avail.x, (avail.y - bottom).max(80.0)), sense);
        let skip = self.editing_note();
        self.show(&ctx, &an, skip);
        if self.cropping.is_some() {
            self.crop_ui(ui, area, &an);
        } else if let Some(t) = &self.tex {
            let [x, y, cw, ch] = self.edit.crop.unwrap_or([0, 0, w, h]);
            let isz = vec2(cw as f32, ch as f32);
            let s = ((area.width() - 24.0) / isz.x).min((area.height() - 24.0) / isz.y).clamp(0.01, 2.0);
            let r = Rect::from_center_size(area.center(), isz * s);
            let uv = Rect::from_min_max(pos2(x as f32 / w as f32, y as f32 / h as f32), pos2((x + cw) as f32 / w as f32, (y + ch) as f32 / h as f32));
            ui.painter().rect_filled(r, 0.0, ui.visuals().extreme_bg_color);
            ui.painter().image(t.id(), r, uv, Color32::WHITE);
            // image d'un passage enlevé : assombrie, pour voir ce qu'on récupérerait
            if self.pos_of(self.cur).is_none() {
                ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(150));
                let g = ui.painter().layout_no_wrap(tr("Passage enlevé").to_string(), FontId::proportional(14.0), Color32::WHITE);
                let tag = Rect::from_center_size(r.center(), g.size() + vec2(24.0, 12.0));
                ui.painter().rect_filled(tag, 14.0, Color32::from_black_alpha(190));
                ui.painter().galley(tag.center() - g.size() / 2.0, g, Color32::WHITE);
            }
            if self.annot && ready {
                self.notes_ui(ui, &an, &aresp, area, r, s, pos2(x as f32, y as f32));
            }
        }
        if busy {
            ui.painter().text(area.center_bottom() - vec2(0.0, 16.0), Align2::CENTER_CENTER, tr("Enregistrement du GIF…"), FontId::proportional(14.0), ui.visuals().text_color());
            ctx.request_repaint_after(Duration::from_millis(100));
        }

        // ---------- boutons de lecture ----------
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 60.0), Sense::hover());
        if let Some(go) = self.transport(ui, row, &an, ready && self.cropping.is_none()) {
            if go != Go::Play {
                self.playing = false; // se déplacer arrête la lecture
            }
            match go {
                Go::Start => self.cur = first,
                Go::Prev => self.cur = self.cur.saturating_sub(1),
                Go::Play => self.toggle_play(),
                Go::Next => self.cur = (self.cur + 1).min(n_src - 1),
                Go::End => self.cur = last,
            }
        }

        // ---------- infos : durée, images, taille … poids ----------
        let (ow, oh) = self.edit.out_size(w, h);
        contained(ui, |ui| {
            split_row(
                ui,
                "gifedit_info",
                |ui| {
                    let info = trf("{0}  ·  {1} images  ·  {2} × {3}", &[&fmt(self.edit.out_ms(self.edit.len())), &n, &ow, &oh]);
                    ui.label(egui::RichText::new(info).color(ui.visuals().weak_text_color()));
                },
                |ui| {
                    // à la demande et pas encore calculé : un bouton « Calculer » à la place du résultat
                    let ask = !self.auto_est && self.est.is_none() && self.est_rx.is_none() && self.est_for.as_ref() != Some(&self.edit);
                    let after = match self.est {
                        _ if ask => String::new(),
                        Some(b) => format!("≈ {}", human(b)),
                        None => tr("calcul…").to_string(),
                    };
                    let txt = format!("{}  {} {} → {}", icons::WEIGHT, tr("Poids"), human(self.orig), after);
                    ui.label(egui::RichText::new(txt).color(ui.visuals().weak_text_color())).on_hover_text(tr("Poids du GIF d'origine, et poids estimé du GIF modifié"));
                    if ask && ui.link(tr("Calculer")).on_hover_text(tr("Calcule le poids du GIF modifié")).clicked() {
                        self.est_ask = true;
                    }
                },
            );
        });

        // ---------- frise ----------
        ui.add_space(4.0);
        if self.timeline(ui, &an, ready && self.cropping.is_none()) {
            self.split(&an);
        }
        if backdrop.clicked() && ready {
            self.click_away(an.total);
        }
        exit
    }

    /// Valide le recadrage en cours.
    fn apply_crop(&mut self, w: u32, h: u32) {
        let Some(c) = self.cropping.take() else { return };
        let [x, y, cw, ch] = c.rect;
        let r = [x.round().max(0.0) as u32, y.round().max(0.0) as u32, cw.round().max(1.0) as u32, ch.round().max(1.0) as u32];
        let r = [r[0].min(w - 1), r[1].min(h - 1), r[2].min(w - r[0].min(w - 1)), r[3].min(h - r[1].min(h - 1))];
        let mut e = self.edit.clone();
        e.crop = if r == [0, 0, w, h] { None } else { Some(r) };
        self.change(e, "crop");
    }

    /// Recadrage : l'image entière, le rectangle gardé (le reste assombri), ses poignées et sa taille.
    fn crop_ui(&mut self, ui: &mut egui::Ui, area: Rect, an: &Anim) {
        let (w, h) = (an.w as f32, an.h as f32);
        let s = ((area.width() - 24.0) / w).min((area.height() - 64.0) / h).clamp(0.01, 2.0);
        let img = Rect::from_center_size(area.center() + vec2(0.0, 18.0), vec2(w, h) * s);
        if let Some(t) = &self.tex {
            ui.painter().image(t.id(), img, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        let to_screen = |r: [f32; 4]| Rect::from_min_size(img.min + vec2(r[0], r[1]) * s, vec2(r[2], r[3]) * s);
        let resp = ui.interact(img.expand(12.0), ui.id().with("gif_crop"), Sense::click_and_drag());
        let Some(c) = self.cropping.as_mut() else { return };
        let sr = to_screen(c.rect);
        // poignées : 1 haut-gauche, 2 haut, 3 haut-droite, 4 droite, 5 bas-droite, 6 bas, 7 bas-gauche, 8 gauche
        let handles = [
            (1u8, sr.left_top()),
            (2, sr.center_top()),
            (3, sr.right_top()),
            (4, sr.right_center()),
            (5, sr.right_bottom()),
            (6, sr.center_bottom()),
            (7, sr.left_bottom()),
            (8, sr.left_center()),
        ];
        let hit = |p: Pos2| handles.iter().find(|(_, q)| q.distance(p) <= 10.0).map(|(i, _)| *i).or(if sr.contains(p) { Some(0) } else { None });
        if let Some(p) = resp.hover_pos() {
            let icon = match hit(p) {
                Some(1 | 5) => CursorIcon::ResizeNwSe,
                Some(3 | 7) => CursorIcon::ResizeNeSw,
                Some(2 | 6) => CursorIcon::ResizeVertical,
                Some(4 | 8) => CursorIcon::ResizeHorizontal,
                Some(_) => CursorIcon::Move,
                None => CursorIcon::Crosshair,
            };
            ui.ctx().set_cursor_icon(icon);
        }
        if resp.drag_started() {
            if let Some(p) = resp.interact_pointer_pos() {
                // en dehors du rectangle : on en trace un nouveau
                let g = hit(p).unwrap_or_else(|| {
                    let q = (p - img.min) / s;
                    c.rect = [q.x.clamp(0.0, w), q.y.clamp(0.0, h), 0.0, 0.0];
                    5
                });
                c.grab = Some((g, p, c.rect));
            }
        }
        if let (Some((g, start, r0)), Some(p)) = (c.grab, resp.interact_pointer_pos()) {
            let d = (p - start) / s;
            let [mut x0, mut y0, mut x1, mut y1] = [r0[0], r0[1], r0[0] + r0[2], r0[1] + r0[3]];
            match g {
                0 => {
                    let dx = d.x.clamp(-x0, w - x1);
                    let dy = d.y.clamp(-y0, h - y1);
                    x0 += dx;
                    x1 += dx;
                    y0 += dy;
                    y1 += dy;
                }
                _ => {
                    if matches!(g, 1 | 7 | 8) {
                        x0 += d.x;
                    }
                    if matches!(g, 3..=5) {
                        x1 += d.x;
                    }
                    if matches!(g, 1..=3) {
                        y0 += d.y;
                    }
                    if matches!(g, 5..=7) {
                        y1 += d.y;
                    }
                }
            }
            let (ax, bx) = (x0.min(x1).clamp(0.0, w), x0.max(x1).clamp(0.0, w));
            let (ay, by) = (y0.min(y1).clamp(0.0, h), y0.max(y1).clamp(0.0, h));
            c.rect = [ax.round(), ay.round(), (bx - ax).round().max(8.0).min(w - ax.round()), (by - ay).round().max(8.0).min(h - ay.round())];
        }
        if resp.drag_stopped() {
            c.grab = None;
        }
        // dessin : extérieur assombri, cadre, poignées, taille
        let sr = to_screen(c.rect);
        let dim = Color32::from_black_alpha(150);
        let p = ui.painter();
        p.rect_filled(Rect::from_min_max(img.min, pos2(img.max.x, sr.min.y)), 0.0, dim);
        p.rect_filled(Rect::from_min_max(pos2(img.min.x, sr.max.y), img.max), 0.0, dim);
        p.rect_filled(Rect::from_min_max(pos2(img.min.x, sr.min.y), pos2(sr.min.x, sr.max.y)), 0.0, dim);
        p.rect_filled(Rect::from_min_max(pos2(sr.max.x, sr.min.y), pos2(img.max.x, sr.max.y)), 0.0, dim);
        p.rect_stroke(sr, 0.0, Stroke::new(3.0_f32, Color32::from_black_alpha(160)));
        p.rect_stroke(sr, 0.0, Stroke::new(1.5_f32, Color32::WHITE));
        for q in [sr.left_top(), sr.center_top(), sr.right_top(), sr.right_center(), sr.right_bottom(), sr.center_bottom(), sr.left_bottom(), sr.left_center()] {
            p.circle_filled(q, 5.5, Color32::from_black_alpha(170));
            p.circle_filled(q, 4.0, Color32::WHITE);
        }
        let size = format!("{} × {}", c.rect[2] as u32, c.rect[3] as u32);
        let g = p.layout_no_wrap(size, FontId::proportional(13.0), Color32::WHITE);
        let tag = Rect::from_min_size(pos2(sr.min.x, (sr.max.y + 6.0).min(img.max.y - g.size().y - 6.0)), g.size() + vec2(12.0, 6.0));
        p.rect_filled(tag, 6.0, Color32::from_black_alpha(180));
        p.galley(tag.min + vec2(6.0, 3.0), g, Color32::WHITE);
        // en haut : Valider · Tout · Annuler
        let bar = Rect::from_min_size(pos2(area.center().x - 170.0, area.min.y + 4.0), vec2(340.0, 30.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(bar).layout(egui::Layout::left_to_right(egui::Align::Center)));
        child.spacing_mut().item_spacing = vec2(8.0, 0.0);
        let (an_w, an_h) = (an.w as f32, an.h as f32);
        if accent_pill(&mut child, icons::CHECK, tr("Valider")).on_hover_text(tr("Entrée")).clicked() {
            self.apply_crop(an.w as u32, an.h as u32);
            return;
        }
        if pill(&mut child, icons::CROP, tr("Tout")).on_hover_text(tr("Toute l'image")).clicked() {
            if let Some(c) = self.cropping.as_mut() {
                c.rect = [0.0, 0.0, an_w, an_h];
            }
        }
        if pill(&mut child, icons::CLOSE, tr("Annuler")).on_hover_text(tr("Échap")).clicked() {
            self.cropping = None;
        }
    }

    /// Boutons de lecture, en pilule centrée dans `row`. Renvoie le bouton cliqué.
    fn transport(&self, ui: &mut egui::Ui, row: Rect, an: &Anim, ready: bool) -> Option<Go> {
        let v = ui.visuals().clone();
        let (text, fill) = (v.text_color(), v.widgets.inactive.weak_bg_fill);
        let acc = accent_of(&v);
        let now = self.edit.to_edit_time(an.start[self.cur.min(an.start.len() - 1)]);
        let time = format!("{} / {}", fmt(self.edit.out_ms(now)), fmt(self.edit.out_ms(self.edit.len())));
        let tw = ui.painter().layout_no_wrap(time.clone(), FontId::monospace(13.0), text).size().x;
        let (b, play, gap, pad) = (36.0, 44.0, 6.0, 8.0);
        let w = pad * 2.0 + b * 4.0 + play + gap * 5.0 + tw + 8.0;
        let bar = Rect::from_center_size(row.center(), vec2(w, 52.0));
        let p = ui.painter();
        p.rect_filled(bar, 26.0, fill);
        p.rect_stroke(bar, 26.0, v.widgets.noninteractive.bg_stroke);
        let play_icon = if self.playing { icons::PAUSE } else { icons::PLAY };
        let buttons = [
            (Go::Start, icons::SKIP_BACK, tr("Début (Début)"), b),
            (Go::Prev, icons::PREV, tr("Image précédente (←)"), b),
            (Go::Play, play_icon, if self.playing { tr("Pause (Espace)") } else { tr("Lecture (Espace)") }, play),
            (Go::Next, icons::NEXT, tr("Image suivante (→)"), b),
            (Go::End, icons::SKIP_FWD, tr("Fin (Fin)"), b),
        ];
        let mut x = bar.left() + pad;
        let mut out = None;
        for (go, icon, tip, size) in buttons {
            let r = Rect::from_center_size(pos2(x + size / 2.0, bar.center().y), vec2(size, size));
            x += size + gap;
            let resp = ui.interact(r, ui.id().with(("gif_transport", go as u8)), if ready { Sense::click() } else { Sense::hover() });
            let hov = ui.ctx().animate_bool_with_time(resp.id.with("h"), ready && resp.hovered(), 0.12);
            let p = ui.painter();
            if go == Go::Play {
                // lecture : rond plein de la couleur d'accent (bordé du texte si l'accent se voit mal ici)
                p.circle_filled(r.center(), size / 2.0, acc.lerp_to_gamma(crate::picker::on_accent(acc), 0.12 * hov));
                if contrast(acc, fill) < 3.0 {
                    p.circle_stroke(r.center(), size / 2.0, Stroke::new(1.5_f32, text));
                }
                p.text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(18.0), crate::picker::on_accent(acc));
            } else {
                if hov > 0.0 {
                    p.circle_filled(r.center(), size / 2.0, v.widgets.hovered.weak_bg_fill.gamma_multiply(hov));
                }
                p.text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(16.0), if ready { text } else { v.weak_text_color() });
            }
            if ready && resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if resp.on_hover_text(tip).clicked() {
                out = Some(go);
            }
        }
        ui.painter().text(pos2(x + 2.0, bar.center().y), Align2::LEFT_CENTER, time, FontId::monospace(13.0), text);
        out
    }

    /// Frise façon éditeur de montage : toute la source en miniatures, les morceaux gardés encadrés et
    /// les passages enlevés grisés (toujours visibles, pour pouvoir les récupérer). Le morceau choisi
    /// a deux poignées à tirer ; « Couper » est posé sur la tête de lecture. En dessous, la règle : un
    /// trait par image et le temps. Clic ou glisser pour se déplacer (aimanté aux bords des morceaux),
    /// Ctrl + molette pour zoomer, molette pour faire défiler. Renvoie vrai si « Couper » a été cliqué.
    fn timeline(&mut self, ui: &mut egui::Ui, an: &Anim, ready: bool) -> bool {
        let ctx = ui.ctx().clone();
        let v = ui.visuals().clone();
        let (text, bg, panel) = (v.text_color(), v.extreme_bg_color, v.panel_fill);
        let acc = accent_of(&v);
        let lanes_h = self.lanes_height();
        let (full, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 120.0 + lanes_h), Sense::click_and_drag());
        let full = full.shrink2(vec2(24.0, 0.0));
        let track = Rect::from_min_size(full.min + vec2(0.0, 32.0), vec2(full.width(), 56.0));
        let ruler = Rect::from_min_max(pos2(full.min.x, track.max.y + 3.0), pos2(full.max.x, track.max.y + 26.0));
        // sous la règle : une barre par annotation, sur des lignes
        let lanes = Rect::from_min_size(pos2(full.min.x, ruler.max.y + 4.0), vec2(full.width(), (lanes_h - 8.0).max(0.0)));
        let total = an.total.max(1) as f32;
        let n_src = an.start.len();
        // zoom (Ctrl + molette, autour de la souris) et défilement (molette) au-dessus de la frise
        if ready && resp.hovered() {
            let (zoom, scroll) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta));
            if let Some(p) = resp.hover_pos() {
                let frac = ((p.x - track.left()) / track.width()).clamp(0.0, 1.0);
                if (zoom - 1.0).abs() > 1e-4 {
                    self.zoom_view(an, zoom, self.view.0 + frac * self.view.1, frac);
                }
                let d = if scroll.x.abs() > scroll.y.abs() { scroll.x } else { scroll.y };
                if lanes.contains(p) && self.lanes().1 > LANES_SHOWN {
                    // au-dessus des barres d'annotations (plus de lignes qu'il n'en tient) : faire défiler les lignes
                    if scroll.y.abs() > 0.5 {
                        let max = self.lanes().1 - LANES_SHOWN;
                        self.lane_scroll = if scroll.y < 0.0 { (self.lane_scroll + 1).min(max) } else { self.lane_scroll.saturating_sub(1) };
                    }
                } else if d != 0.0 && self.view.1 < total {
                    self.view.0 -= d / track.width() * self.view.1;
                }
            }
        }
        self.view.1 = self.view.1.clamp(1.0, total);
        // pendant la lecture, la frise suit la tête de lecture
        let head = an.start[self.cur.min(n_src - 1)];
        if self.playing && ((head as f32) < self.view.0 || head as f32 > self.view.0 + self.view.1) {
            self.view.0 = head as f32;
        }
        self.view.0 = self.view.0.clamp(0.0, (total - self.view.1).max(0.0));
        let (v0, vl) = self.view;
        let x_of = |t: f32| track.left() + (t - v0) / vl * track.width();
        let t_of = |x: f32| (v0 + (x - track.left()) / track.width() * vl).clamp(0.0, total - 1.0);
        // une poignée du morceau choisi sous la souris ?
        let grip_at = |e: &Edit, sel: Option<usize>, p: Pos2| -> Option<(usize, bool)> {
            let i = sel?;
            let &(a, b) = e.pieces.get(i)?;
            if p.y < track.top() - 6.0 || p.y > track.bottom() + 6.0 {
                return None;
            }
            let (da, db) = ((x_of(a as f32) - p.x).abs(), (x_of(b as f32) - p.x).abs());
            if da <= 10.0 && da <= db {
                Some((i, true))
            } else if db <= 10.0 {
                Some((i, false))
            } else {
                None
            }
        };

        // tête de lecture : une poignée au-dessus de la frise, à attraper même quand la tête est sur le
        // bord d'un morceau (dans la frise, la poignée du morceau passe en premier)
        let xh = x_of(head as f32);
        let head_shown = xh >= track.left() - 1.0 && xh <= track.right() + 1.0;
        let knob = Rect::from_min_max(pos2(xh - 7.0, track.top() - 26.0), pos2(xh + 7.0, track.top() - 12.0));
        let on_knob = |p: Pos2| head_shown && knob.expand2(vec2(5.0, 3.0)).contains(p);
        // « Couper » à côté de cette poignée (à gauche tout au bout de la frise), quand la tête de
        // lecture est dans un morceau et pas à son début
        let can_split = self.edit.piece_at(head).is_some_and(|i| head > self.edit.pieces[i].0);
        let mut split = false;
        let bubble = (ready && can_split && head_shown).then(|| {
            let on = crate::picker::on_accent(acc);
            let g = ui.painter().layout_no_wrap(format!("{}  {}", icons::CUT, tr("Couper")), FontId::proportional(12.5), on);
            let bw = g.size().x + 22.0;
            let cx = if xh + 14.0 + bw <= full.right() + 8.0 { xh + 14.0 + bw / 2.0 } else { xh - 14.0 - bw / 2.0 };
            let br = Rect::from_center_size(pos2(cx, knob.center().y), vec2(bw, 24.0));
            let r = ui.interact(br, ui.id().with("gif_split_here"), Sense::click());
            let hov = ctx.animate_bool_with_time(r.id.with("h"), r.hovered(), 0.12);
            if r.hovered() {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            split = r.on_hover_text(tr("Couper ici (S)")).clicked();
            (br, g, hov)
        });

        // souris : tirer une poignée, ou se déplacer ; un clic choisit le morceau (ou rien, dans un
        // passage enlevé)
        if ready {
            let (pressed, down, pos) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.interact_pos()));
            let bars = self.bar_rects(lanes, &x_of);
            // au survol d'une barre : ce que c'est (en entier, même si la barre est trop courte) et son passage
            if self.drag.is_none() {
                if let Some(&(i, _)) = resp.hover_pos().and_then(|p| bars.iter().find(|(_, r)| r.contains(p))) {
                    let n = &self.edit.notes[i];
                    let (icon, name) = crate::annot::op_label(&n.op);
                    let name = match &n.op {
                        crate::annot::Op::Text { text, .. } => format!("« {} »", text.replace('\n', " ")),
                        _ => name,
                    };
                    let when = trf("Visible de {0} à {1}", &[&fmt(n.from), &fmt(n.to)]);
                    resp.clone().on_hover_text_at_pointer(format!("{icon}  {name}\n{when}"));
                }
            }
            if let Some(p) = resp.hover_pos() {
                let on_bar = bars.iter().find(|(_, r)| r.contains(p)).map(|(i, r)| Some(*i) == self.nsel && ((p.x - r.left()).abs() <= 7.0 || (p.x - r.right()).abs() <= 7.0));
                let icon = match &self.drag {
                    Some(Drag::Seek) => CursorIcon::Grabbing,
                    Some(Drag::Edge(..)) | Some(Drag::Bar(_, 1 | 2, ..)) => CursorIcon::ResizeHorizontal,
                    Some(Drag::Bar(..)) => CursorIcon::Grabbing,
                    None if on_bar == Some(true) => CursorIcon::ResizeHorizontal,
                    None if on_bar == Some(false) => CursorIcon::Grab,
                    None if lanes.contains(p) => CursorIcon::Default,
                    None if on_knob(p) => CursorIcon::Grab,
                    None if grip_at(&self.edit, self.sel, p).is_some() => CursorIcon::ResizeHorizontal,
                    None => CursorIcon::PointingHand,
                };
                ctx.set_cursor_icon(icon);
            }
            if pressed && resp.hovered() {
                if let Some(p) = pos {
                    self.playing = false;
                    if lanes.contains(p) {
                        // une barre d'annotation : la choisir (mode Annoter), puis la déplacer ou tirer un bout
                        if let Some(&(i, r)) = bars.iter().find(|(_, r)| r.contains(p)) {
                            let part = if Some(i) != self.nsel {
                                0
                            } else if (p.x - r.left()).abs() <= 7.0 {
                                1
                            } else if (p.x - r.right()).abs() <= 7.0 {
                                2
                            } else {
                                0
                            };
                            let from = self.edit.notes[i].from;
                            self.drag = Some(Drag::Bar(i, part, t_of(p.x) - from as f32, self.edit.clone()));
                            self.select_note(i, an);
                        } else {
                            self.nsel = None; // clic dans le vide : plus rien de choisi
                        }
                    } else {
                        self.drag = Some(match grip_at(&self.edit, self.sel, p) {
                            Some((i, left)) if !on_knob(p) => Drag::Edge(i, left, self.edit.clone()),
                            _ => Drag::Seek,
                        });
                    }
                }
            }
            match (&self.drag, pos) {
                (Some(Drag::Seek), Some(p)) if down => {
                    // aimanté aux bords des morceaux à moins de 8 pixels
                    let mut t = t_of(p.x);
                    let edges = self.edit.pieces.iter().flat_map(|&(a, b)| [a, b]);
                    if let Some(e) = edges.filter(|&e| (e as f32) < total).find(|&e| (x_of(e as f32) - p.x).abs() <= 8.0) {
                        t = e as f32;
                    }
                    self.cur = frame_of(an, t as u32);
                }
                (Some(Drag::Edge(i, left, _)), Some(p)) if down => {
                    let (i, left) = (*i, *left);
                    let (lo, hi) = self.edit.edge_range(i, left, an.total);
                    // sur le bord d'image le plus proche, ou sur la tête de lecture si elle est tout près
                    let mut t = if (x_of(head as f32) - p.x).abs() <= 8.0 { head } else { boundary(an, t_of(p.x)) };
                    t = t.clamp(lo, hi);
                    if left {
                        t = an.start[frame_of(an, t)].max(lo);
                    } else {
                        t = an.start.get(frame_of(an, t - 1) + 1).copied().unwrap_or(an.total).min(hi);
                    }
                    let e = self.edit.with_edge(i, left, t);
                    if e != self.edit {
                        self.edit = e;
                    }
                    // l'image montrée est celle du bord : la première gardée, ou la dernière
                    self.cur = if left { frame_of(an, t) } else { frame_of(an, t - 1) };
                }
                (Some(Drag::Bar(i, part, grab, _)), Some(p)) if down => {
                    let (i, part, grab) = (*i, *part, *grab);
                    // aimantée à la tête de lecture et aux bords des morceaux, sinon au bord d'image le plus proche
                    let snap = |x: f32, t: f32| -> u32 {
                        let near = std::iter::once(head).chain(self.edit.pieces.iter().flat_map(|&(a, b)| [a, b])).find(|&e| (x_of(e as f32) - x).abs() <= 8.0);
                        near.unwrap_or_else(|| boundary(an, t))
                    };
                    let min = an.delay.iter().copied().min().unwrap_or(20).max(1);
                    let Note { from, to, .. } = self.edit.notes[i].clone();
                    let (nf, nt) = match part {
                        1 => (snap(p.x, t_of(p.x)).min(to.saturating_sub(min)), to),
                        2 => (from, snap(p.x, t_of(p.x)).max(from + min).min(an.total)),
                        _ => {
                            let len = to - from;
                            let x0 = p.x - grab / vl * track.width();
                            let f = snap(x0, t_of(p.x) - grab).min(an.total.saturating_sub(len));
                            (f, f + len)
                        }
                    };
                    let n = &mut self.edit.notes[i];
                    (n.from, n.to) = (nf, nt);
                }
                _ => {}
            }
            if !down {
                // poignée ou barre relâchée : une seule étape à annuler pour tout le glisser
                match self.drag.take() {
                    Some(Drag::Edge(_, _, before)) if before != self.edit => self.hist.commit(&before, "trim"),
                    Some(Drag::Bar(_, _, _, before)) if before != self.edit => self.hist.commit(&before, "range"),
                    _ => {}
                }
            }
            if resp.clicked() {
                if let Some(p) = resp.interact_pointer_pos() {
                    if track.expand2(vec2(0.0, 6.0)).contains(p) && grip_at(&self.edit, self.sel, p).is_none() {
                        self.sel = self.edit.piece_at(t_of(p.x) as u32);
                    }
                }
            }
        }

        let p = ui.painter().with_clip_rect(full.expand2(vec2(10.0, 4.0)));
        let clip = p.with_clip_rect(track);
        clip.rect_filled(track, 4.0, bg);
        // miniatures sur toute la source et toute la hauteur, calées sur le temps (elles ne glissent pas
        // en zoomant)
        let th = track.height();
        let [_, _, cw, ch] = self.edit.crop.unwrap_or([0, 0, an.w as u32, an.h as u32]);
        let tw = (th * cw as f32 / ch.max(1) as f32).clamp(16.0, th * 3.0);
        let tile = tw / track.width() * vl; // ms par miniature
        let mut budget = 4; // miniatures créées par image de l'interface
        let mut missing = false;
        let mut j = (v0 / tile).floor();
        while x_of(j * tile) < track.right() {
            let x = x_of(j * tile);
            let mid = ((j + 0.5) * tile).clamp(0.0, total - 1.0) as u32;
            if j * tile < total {
                match self.thumb(&ctx, an, frame_of(an, mid), (th * 2.0) as u32, &mut budget) {
                    Some(id) => {
                        // la dernière miniature est coupée à la fin de la source
                        let r = Rect::from_min_size(pos2(x, track.top()), vec2(tw, th));
                        let shown = Rect::from_min_max(r.min, pos2(r.right().min(x_of(total)), r.bottom()));
                        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(shown.width() / r.width(), 1.0));
                        clip.image(id, shown, uv, Color32::WHITE);
                    }
                    None => missing = true,
                }
            }
            j += 1.0;
        }
        if missing {
            ctx.request_repaint(); // les miniatures suivantes à la prochaine image
        }
        // passages enlevés : grisés et hachurés
        for (a, b) in self.edit.gaps(an.total) {
            let r = Rect::from_min_max(pos2(x_of(a as f32), track.top()), pos2(x_of(b as f32), track.bottom()));
            if r.max.x < track.left() || r.min.x > track.right() {
                continue;
            }
            clip.rect_filled(r, 0.0, Color32::from_black_alpha(170));
            let hatch = p.with_clip_rect(r.intersect(track));
            let mut x = r.left() - track.height();
            while x < r.right() {
                hatch.line_segment([pos2(x, track.bottom()), pos2(x + track.height(), track.top())], Stroke::new(1.0_f32, Color32::from_white_alpha(28)));
                x += 9.0;
            }
        }
        // coupes entre deux morceaux qui se touchent : un espace de la couleur du fond, et au milieu une
        // barre de la couleur du texte qui dépasse un peu de la frise (bien visible sur tous les thèmes,
        // quelles que soient les miniatures)
        let cuts: Vec<u32> = self.edit.pieces.windows(2).filter(|w| w[0].1 == w[1].0).map(|w| w[0].1).collect();
        for &c in &cuts {
            let x = x_of(c as f32);
            if x < track.left() - 4.0 || x > track.right() + 4.0 {
                continue;
            }
            clip.rect_filled(Rect::from_center_size(pos2(x, track.center().y), vec2(7.0, track.height())), 0.0, panel);
            p.rect_filled(Rect::from_min_max(pos2(x - 1.0, track.top() - 3.0), pos2(x + 1.0, track.bottom() + 3.0)), 1.0, text);
        }
        // morceaux gardés : un cadre fin ; le morceau choisi, un cadre épais et deux poignées (rien ne
        // dépasse de la frise quand un morceau continue hors de la partie visible)
        let p = p.with_clip_rect(Rect::from_min_max(pos2(track.left() - 7.0, full.top()), pos2(track.right() + 7.0, ruler.top() + 1.5)));
        let mark = if contrast(acc, bg) >= 3.0 { acc } else { text };
        for (i, &(a, b)) in self.edit.pieces.iter().enumerate() {
            // le cadre s'arrête avant l'espace d'une coupe
            let (ia, ib) = (if cuts.contains(&a) { 4.0 } else { 1.5 }, if cuts.contains(&b) { 4.0 } else { 1.5 });
            let r = Rect::from_min_max(pos2(x_of(a as f32) + ia, track.top()), pos2(x_of(b as f32) - ib, track.bottom()));
            if r.max.x < track.left() - 12.0 || r.min.x > track.right() + 12.0 || self.sel == Some(i) {
                continue;
            }
            p.rect_stroke(r, 4.0, Stroke::new(1.5_f32, text.gamma_multiply(0.55)));
        }
        if let Some(&(a, b)) = self.sel.and_then(|i| self.edit.pieces.get(i)) {
            let r = Rect::from_min_max(pos2(x_of(a as f32), track.top() - 1.5), pos2(x_of(b as f32), track.bottom() + 1.5));
            p.rect_stroke(r, 5.0, Stroke::new(2.5_f32, mark));
            let on = crate::picker::on_accent(acc);
            for x in [r.left(), r.right()] {
                if x < track.left() - 12.0 || x > track.right() + 12.0 {
                    continue;
                }
                let hdl = Rect::from_center_size(pos2(x, track.center().y), vec2(11.0, r.height() + 2.0));
                p.rect_filled(hdl, 4.0, acc);
                if mark != acc {
                    p.rect_stroke(hdl, 4.0, Stroke::new(1.5_f32, mark));
                }
                for dy in [-6.0, 0.0, 6.0] {
                    p.line_segment([pos2(x - 2.5, track.center().y + dy), pos2(x + 2.5, track.center().y + dy)], Stroke::new(1.5_f32, on));
                }
            }
        }

        // règle : un trait par image (un sur n s'ils sont trop serrés), un grand trait et le temps
        let p = ui.painter().with_clip_rect(full.expand2(vec2(10.0, 4.0)));
        let px_per_ms = track.width() / vl;
        let avg = total / n_src as f32;
        let every = ((4.0 / (avg * px_per_ms)).ceil() as usize).max(1);
        let tick = text.gamma_multiply(0.45);
        let mut k = frame_of(an, v0 as u32) / every * every;
        while k < n_src {
            let x = x_of(an.start[k] as f32);
            if x > track.right() + 1.0 {
                break;
            }
            if x >= track.left() - 1.0 {
                p.line_segment([pos2(x, ruler.top()), pos2(x, ruler.top() + 4.0)], Stroke::new(1.0_f32, tick));
            }
            k += every;
        }
        let step = [100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0, 30000.0, 60000.0].into_iter().find(|s| s * px_per_ms >= 64.0).unwrap_or(60000.0);
        let mut t = (v0 / step).floor() * step;
        while t <= v0 + vl {
            let x = x_of(t);
            if x >= track.left() - 1.0 {
                p.line_segment([pos2(x, ruler.top()), pos2(x, ruler.top() + 9.0)], Stroke::new(1.0_f32, text.gamma_multiply(0.75)));
                let ms = t.round() as u32;
                let label = if step >= 1000.0 { format!("{}:{:02}", ms / 60000, (ms % 60000) / 1000) } else { format!("{}:{:04.1}", ms / 60000, (ms % 60000) as f32 / 1000.0) };
                let g = p.layout_no_wrap(label, FontId::proportional(11.0), text.gamma_multiply(0.8));
                if x + 3.0 + g.size().x <= full.right() + 8.0 {
                    p.galley(pos2(x + 3.0, ruler.top() + 6.0), g, text.gamma_multiply(0.8));
                }
            }
            t += step;
        }

        // barres des annotations
        self.draw_bars(ui, &p, lanes, &self.bar_rects(lanes, &x_of));

        // tête de lecture : trait blanc bordé de noir, lisible sur n'importe quel fond, et sa poignée en
        // haut (onglet pointé vers la frise, deux traits pour dire qu'on peut l'attraper)
        if head_shown {
            let dark = Color32::from_black_alpha(190);
            let (top, bot) = (pos2(xh, knob.bottom()), pos2(xh, if lanes.height() > 0.0 { lanes.bottom() } else { ruler.top() + 4.0 }));
            p.line_segment([top, bot], Stroke::new(4.0_f32, dark));
            p.line_segment([top, bot], Stroke::new(2.0_f32, Color32::WHITE));
            let grab = matches!(self.drag, Some(Drag::Seek)) || resp.hover_pos().is_some_and(on_knob);
            let k = if grab { knob.expand(1.0) } else { knob };
            let shape = vec![k.left_top(), k.right_top(), pos2(k.right(), k.bottom() - 3.0), pos2(xh, k.bottom() + 5.0), pos2(k.left(), k.bottom() - 3.0)];
            p.add(egui::Shape::convex_polygon(shape, Color32::WHITE, Stroke::new(1.5_f32, dark)));
            for dx in [-2.0, 2.0] {
                p.line_segment([pos2(xh + dx, k.top() + 4.0), pos2(xh + dx, k.bottom() - 4.0)], Stroke::new(1.2_f32, Color32::from_gray(70)));
            }
        }
        if let Some((br, g, hov)) = bubble {
            let on = crate::picker::on_accent(acc);
            p.rect_filled(br, 12.0, acc.lerp_to_gamma(on, 0.12 * hov));
            if contrast(acc, panel) < 3.0 {
                p.rect_stroke(br, 12.0, Stroke::new(1.5_f32, text));
            }
            p.galley(br.center() - g.size() / 2.0, g, on);
        }
        // zoomée : petite barre de défilement sous la règle
        if vl < total {
            let bar = Rect::from_min_max(pos2(track.left() + track.width() * v0 / total, full.max.y - 3.0), pos2(track.left() + track.width() * (v0 + vl) / total, full.max.y));
            p.rect_filled(bar, 2.0, text.gamma_multiply(0.35));
        }
        split
    }

    /// Zoom de la frise d'un facteur `z`, en gardant le temps `at` (ms de la source) à la même place
    /// (`frac` : sa position dans la partie visible, de 0 à 1).
    fn zoom_view(&mut self, an: &Anim, z: f32, at: f32, frac: f32) {
        let total = an.total.max(1) as f32;
        // au plus près : 8 images à l'écran
        let min_len = (an.delay.iter().copied().min().unwrap_or(100) as f32 * 8.0).min(total);
        let nl = (self.view.1 / z).clamp(min_len, total);
        self.view = ((at - frac * nl).clamp(0.0, total - nl), nl);
    }
}

/// L'image de la source affichée au temps `t` (ms).
fn frame_of(an: &Anim, t: u32) -> usize {
    an.start.partition_point(|&s| s <= t).saturating_sub(1)
}

/// Le bord d'image (début d'une image, ou fin du GIF) le plus proche du temps `t`.
fn boundary(an: &Anim, t: f32) -> u32 {
    let k = an.start.partition_point(|&s| s as f32 <= t);
    let before = an.start[k.saturating_sub(1)];
    let after = an.start.get(k).copied().unwrap_or(an.total);
    if t - before as f32 <= after as f32 - t {
        before
    } else {
        after
    }
}


/// « 1.5 », « 2 », « 0.25 »
fn trim_num(v: f32) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

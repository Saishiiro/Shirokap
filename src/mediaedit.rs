//! Éditeur de GIF et de vidéo : couper en morceaux et en enlever, changer la vitesse, recadrer,
//! redimensionner, annoter, avec annuler / rétablir et le poids estimé du résultat. S'ouvre dans la
//! galerie à la place de l'éditeur d'annotations quand la capture est un GIF ou une vidéo.
//!
//! Le montage lui-même (morceaux, vitesse, recadrage, taille, annotations, historique) est dans
//! `montage.rs`, sans rien de propre à un format. Ici : l'affichage, la frise, la lecture. La lecture et
//! l'écriture d'un GIF sont dans `gifanim.rs`, le décodage d'une vidéo dans `video.rs`.
use crate::common::*;
use crate::editor::Exit;
use crate::gallery::form::{accent_pill, chip, ghost, icon_pill, number, pill, split_row_of, split_widths};
use crate::gallery::vplayer::trim_num;
use crate::gallery::ui_kit::{accent_of, close_dropdown, confirm_dialog, contained, contrast, dropdown, menu_item};
use crate::i18n::*;
use crate::icons;
use crate::kinds;
use crate::annot::ShapeKind;
use crate::montage::{Edit, History, Note, OutFrame, Sound, SPEED_MAX, SPEED_MIN};
use crate::vdec::Player;
use crate::vexport::{self, Codec};
use eframe::egui::{self, pos2, vec2, Align2, Color32, CursorIcon, FontId, Key, Pos2, Rect, Sense, Stroke};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};

mod gifanim;
mod notes;
mod paint;
mod sound;
mod togif;
mod video;
use gifanim::{Anim, Count, State};
use notes::{ATool, NDrag, Typing, LANES_SHOWN, LANE_H};

/// Ce qu'on modifie : un GIF (tout en mémoire) ou une vidéo (décodée à la demande). La taille et le
/// début et la durée de chaque image (ms) sont communs : le montage, la frise et les annotations ne
/// voient que ça.
struct Media {
    w: usize,
    h: usize,
    start: Vec<u32>,
    delay: Vec<u32>,
    total: u32,
    kind: Kind,
}

enum Kind {
    Gif(Anim),
    Video(VInfo),
}

/// Ce qu'il faut savoir d'une vidéo pour la lire et l'exporter.
#[derive(Clone, Copy)]
struct VInfo {
    /// instant de la première image chez Media Foundation (secondes) : le 0 de l'éditeur
    t0: f64,
    /// son format, et si ce PC sait l'encoder (sinon l'export se fait en H.264)
    codec: Option<Codec>,
    native: bool,
    /// débit de l'export (bits par seconde) dans son format, et en H.264
    rate: u32,
    rate_h264: u32,
}

impl VInfo {
    /// Le format proposé d'abord : celui de l'original si on sait l'encoder, sinon H.264.
    fn default_codec(&self) -> Codec {
        match self.codec {
            Some(c) if self.native => c,
            _ => Codec::H264,
        }
    }

    /// Débit de l'export dans ce format.
    fn rate_of(&self, c: Codec) -> u32 {
        if c == Codec::H264 {
            self.rate_h264
        } else {
            self.rate
        }
    }
}

impl Media {
    fn of_gif(an: Anim) -> Media {
        Media { w: an.w, h: an.h, start: an.start.clone(), delay: an.delay.clone(), total: an.total, kind: Kind::Gif(an) }
    }

    fn gif(&self) -> Option<&Anim> {
        match &self.kind {
            Kind::Gif(a) => Some(a),
            Kind::Video(_) => None,
        }
    }

    fn is_video(&self) -> bool {
        matches!(self.kind, Kind::Video(_))
    }

    fn vinfo(&self) -> Option<VInfo> {
        match self.kind {
            Kind::Video(v) => Some(v),
            Kind::Gif(_) => None,
        }
    }
}

/// Ce que le fil de chargement rapporte : le GIF ou la vidéo, et pour une vidéo son lecteur (ouvrir
/// ses pistes audio prend un moment).
struct Loaded {
    media: Media,
    player: Option<Player>,
}

/// Lit la chronologie de la vidéo et ouvre son lecteur (le son de la piste 1, le mélange). Regarde aussi
/// son format, si ce PC sait l'encoder, et les débits de l'export.
fn load_video(path: &Path) -> Result<Loaded, String> {
    let t = video::timing(path)?;
    let player = Player::open(path, 0.0);
    let codec = vexport::source_codec(path);
    let native = codec.is_some_and(vexport::can_encode);
    let info = VInfo { t0: t.t0, codec, native, rate: vexport::bitrate(path, codec, codec.unwrap_or(Codec::H264)), rate_h264: vexport::bitrate(path, codec, Codec::H264) };
    log(&format!("video editor: {} (encoder here: {native})", codec.map_or("other format", Codec::name)));
    Ok(Loaded { media: Media { w: t.w, h: t.h, start: t.start, delay: t.delay, total: t.total, kind: Kind::Video(info) }, player })
}

/// La vidéo ouverte : les fils qui décodent l'image à l'arrêt et les miniatures, et le lecteur (image et
/// son) pour la lecture.
struct Live {
    stills: video::Stills,
    thumbs: video::Thumbs,
    player: Option<Player>,
    /// image à l'arrêt affichée (None : la texture montre une image du lecteur)
    shown: Option<usize>,
    /// volume appliqué au lecteur
    vol: Option<f32>,
    /// vitesse de lecture appliquée au lecteur
    rate: Option<f32>,
    /// le volume de chaque piste a été donné au lecteur
    tracks_set: bool,
    /// réglage du son du fichier donné au lecteur
    sound: Sound,
    /// où la lecture a mis la tête de lecture
    ticked: usize,
    t0: f64,
    /// l'image affichée, et les annotations dessinées
    pic: paint::Pic,
    painted: paint::Painted,
}

/// Boutons de lecture sous l'image.
#[derive(Clone, Copy, PartialEq)]
enum Go {
    Start,
    Back5,
    Prev,
    Play,
    Next,
    Fwd5,
    End,
}

/// Recadrage en cours : le rectangle (pixels de la source) et la poignée tenue.
struct Cropping {
    rect: [f32; 4], // x, y, largeur, hauteur
    grab: Option<(u8, Pos2, [f32; 4])>, // poignée (0 déplacer, 1..=8 bords et coins), souris et rectangle au départ
    /// proportions imposées (largeur, hauteur), ou libres
    ratio: Option<(u32, u32)>,
}

/// Les formats tout prêts du recadrage (le premier : libre).
const RATIOS: [(Option<(u32, u32)>, &str); 5] = [(None, ""), (Some((16, 9)), "16:9"), (Some((9, 16)), "9:16"), (Some((1, 1)), "1:1"), (Some((4, 3)), "4:3")];

/// Le plus grand rectangle aux proportions `r` dans l'image `w` × `h`, centré au plus près de `c`.
fn fit_ratio(r: f32, (w, h): (f32, f32), c: Pos2) -> [f32; 4] {
    let (rw, rh) = if w / h > r { (h * r, h) } else { (w, w / r) };
    let x = (c.x - rw / 2.0).clamp(0.0, w - rw);
    let y = (c.y - rh / 2.0).clamp(0.0, h - rh);
    [x.round(), y.round(), rw.round(), rh.round()]
}

/// La taille de sortie : celle du montage ; pour une vidéo, en nombres pairs (ce que l'export écrit).
fn out_size_of(e: &Edit, (w, h): (u32, u32), video: bool) -> (u32, u32) {
    let (ow, oh) = e.out_size(w, h);
    if video {
        ((ow / 2 * 2).max(16.min(ow)), (oh / 2 * 2).max(16.min(oh)))
    } else {
        (ow, oh)
    }
}

/// Les hauteurs standard d'une vidéo, proposées quand elles sont plus petites que l'image recadrée.
const HEIGHTS: [u32; 3] = [1080, 720, 480];

/// Ce que fait le bouton de la souris enfoncé sur la frise.
enum Drag {
    /// déplacer la tête de lecture
    Seek,
    /// tirer un bord du morceau (le gauche si vrai) ; le montage d'avant, pour annuler le glisser en une
    /// fois ; où était la tête de lecture au début (le bord s'y aimante : pas à la tête de lecture qui le
    /// suit pendant le glisser, sinon le bord droit, qui la met une image avant lui, recule sans fin)
    Edge(usize, bool, Edit, u32),
    /// la barre d'une annotation sous la frise : la déplacer (0, dans le temps et d'une ligne à
    /// l'autre), tirer son début (1) ou sa fin (2) ; où on l'a attrapée (ms depuis son début, pixels
    /// depuis son haut) et le montage d'avant
    Bar(usize, u8, f32, f32, Edit),
    /// le curseur de la barre de défilement des lignes d'annotations (où on l'a attrapé, depuis son haut)
    Scroll(f32),
}

pub struct MediaEdit {
    path: PathBuf,
    /// le fichier lu : l'original, ou, une fois l'original remplacé, sa copie gardée de côté (cachée,
    /// effacée à la fermeture) ; l'éditeur reste ouvert et le montage s'applique toujours à la source
    src: PathBuf,
    /// une vidéo (sinon un GIF)
    video: bool,
    loading: Option<mpsc::Receiver<Result<Loaded, String>>>,
    anim: Option<Arc<Media>>,
    live: Option<Live>,
    error: Option<String>,
    // montage
    edit: Edit,
    hist: History,
    frames: Vec<OutFrame>,
    frames_of: Option<Edit>,
    cur: usize,         // image de la source sous la tête de lecture (gardée ou dans un passage enlevé)
    sel: Option<usize>, // morceau choisi : ses poignées sont affichées
    playing: bool,
    resume: bool, // lecture arrêtée le temps de déplacer la tête de lecture : elle reprend au lâcher
    next_at: Instant,
    // affichage
    tex: Option<egui::TextureHandle>,
    shown: Option<(usize, State)>, // image du GIF affichée, et son écran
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
    fade: bool, // vidéo : les prochaines annotations en fondu
    nsel: Option<usize>, // annotation choisie
    ndrag: Option<NDrag>,
    typing: Option<Typing>,
    lane_scroll: usize, // première ligne visible des barres d'annotations
    /// barre d'annotation qu'on déplace : laquelle, où elle ira, et le haut de la barre qui suit la souris
    bar_drop: Option<(usize, crate::montage::LaneDrop, f32)>,
    /// dernier défilement automatique des lignes (en tirant une barre au-delà du haut ou du bas)
    lane_tick: f64,
    /// vitesse de lecture dans l'éditeur (pour regarder plus vite ou plus lentement ; ne change pas le
    /// fichier). La vitesse finale la règle aussi quand elle change : la dernière réglée des deux compte.
    rate: f32,
    /// vitesse finale vue en dernier (un changement, même par annuler ou rétablir, règle la lecture)
    seen_speed: f32,
    /// vidéo : la fenêtre des pistes audio ouverte, et le volume de chaque piste (0 à 1)
    tracks_open: bool,
    tvol: [f32; 8],
    /// pistes audio de la vidéo (0 : pas de son)
    n_tracks: usize,
    /// celles déjà coupées par un export d'avant (du silence)
    cut_tracks: [bool; 8],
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
    /// le montage tel qu'il a été enregistré la dernière fois (l'éditeur reste ouvert après)
    saved: Option<Edit>,
    /// « Enregistré : … », tant que le montage est celui d'alors
    notice: Option<(Edit, String)>,
    // export d'une vidéo : la fenêtre du format (remplacer l'original ?, format choisi), l'export en
    // cours (et s'il remplace l'original), l'annulation demandée
    export_ask: Option<(bool, Codec)>,
    export: Option<(vexport::Job, bool, Option<PathBuf>)>,
    /// « Annuler » de l'export : quand
    export_cancel: Option<Instant>,
    /// l'export en cours est celui d'un GIF tiré de la vidéo
    export_gif: bool,
    /// la fenêtre « Exporter en GIF » : le morceau (None : tout le montage) ; largeur et images par seconde
    /// (les dernières choisies)
    gif_ask: Option<Option<usize>>,
    gif_width: u32,
    gif_fps: u32,
    gif_weight: togif::Weight,
    /// « Enregistrer l'image affichée » : demandé (l'image est celle où la lecture s'arrête), en cours
    pic_ask: bool,
    pic_rx: Option<mpsc::Receiver<Result<PathBuf, String>>>,
    // son de la lecture d'une vidéo : volume (0 à 100) et muet, ceux de la visionneuse
    vol: u32,
    muted: bool,
    vol_out: Option<(u32, bool, bool)>, // changé ici : à reprendre dans les réglages (et à garder si vrai)
}

/// « 0:01.40 »
fn fmt(ms: u32) -> String {
    format!("{}:{:05.2}", ms / 60000, (ms % 60000) as f32 / 1000.0)
}

impl MediaEdit {
    pub fn open(path: &Path) -> Option<MediaEdit> {
        let video = is_video(path);
        if !(is_gif(path) || video) || !path.exists() {
            return None;
        }
        let (tx, rx) = mpsc::channel();
        let p = path.to_path_buf();
        std::thread::spawn(move || {
            crate::common::thread_role("editor load");
            let r = if video { load_video(&p) } else { Anim::load(&p).map(|an| Loaded { media: Media::of_gif(an), player: None }) };
            let _ = tx.send(r);
        });
        if let Some(dir) = path.parent() {
            clean_kept(dir);
        }
        Some(MediaEdit {
            path: path.to_path_buf(),
            src: path.to_path_buf(),
            video,
            loading: Some(rx),
            anim: None,
            live: None,
            error: None,
            edit: Edit::new(0),
            hist: History::default(),
            frames: Vec::new(),
            frames_of: None,
            cur: 0,
            sel: None,
            playing: false,
            resume: false,
            next_at: Instant::now(),
            tex: None,
            shown: None,
            thumbs: HashMap::new(),
            thumbs_for: None,
            view: (0.0, 1.0),
            drag: None,
            tex_key: None,
            annot: false,
            tool: ATool::Select,
            shape: ShapeKind::Arrow,
            col: [239, 68, 68],
            width: 4.0,
            tsize: 24.0,
            fade: false,
            nsel: None,
            ndrag: None,
            typing: None,
            lane_scroll: 0,
            bar_drop: None,
            lane_tick: 0.0,
            rate: 1.0,
            seen_speed: 1.0,
            tracks_open: false,
            tvol: [1.0; 8],
            n_tracks: 0,
            cut_tracks: [false; 8],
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
            saved: None,
            notice: None,
            export_ask: None,
            export: None,
            export_cancel: None,
            export_gif: false,
            gif_ask: None,
            gif_width: 480,
            gif_fps: 15,
            gif_weight: Default::default(),
            pic_ask: false,
            pic_rx: None,
            vol: 100,
            muted: false,
            vol_out: None,
        })
    }

    /// Volume (0 à 100) et muet de la visionneuse, donnés par la galerie à chaque image : la lecture
    /// d'une vidéo dans l'éditeur a le même son.
    pub fn set_volume(&mut self, vol: u32, muted: bool) {
        (self.vol, self.muted) = (vol.min(100), muted);
    }

    /// Le son changé dans l'éditeur, à reprendre dans les réglages de la visionneuse : volume, muet, et
    /// s'il faut l'enregistrer tout de suite (fin d'un glisser, clic).
    pub fn volume_change(&mut self) -> Option<(u32, bool, bool)> {
        self.vol_out.take()
    }

    /// Réglage « Estimer le poids automatiquement », donné par la galerie à chaque image (il peut changer
    /// pendant que l'éditeur est ouvert).
    pub fn set_auto_estimate(&mut self, on: bool) {
        self.auto_est = on;
    }

    /// Des changements pas encore enregistrés ?
    fn dirty(&self) -> bool {
        self.typing.is_some()
            || match &self.saved {
                Some(e) => *e != self.edit,
                None => self.anim.as_ref().is_some_and(|an| !self.edit.is_identity(an.total)),
            }
    }

    /// Enregistré (une copie, ou l'original remplacé) : l'éditeur reste ouvert, avec le montage, pour
    /// continuer ou enregistrer encore (dans un autre format…).
    fn saved_to(&mut self, p: &Path) {
        self.saved = Some(self.edit.clone());
        self.wrote(p);
    }

    /// Dit ce qui vient d'être écrit (sans que le montage soit forcément enregistré : une image gardée, un
    /// GIF tiré de la vidéo).
    fn wrote(&mut self, p: &Path) {
        self.error = None;
        let what = if p == self.path {
            tr("Original remplacé").to_string()
        } else {
            trf("Enregistré : {0}", &[&p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()])
        };
        self.notice = Some((self.edit.clone(), what));
    }

    /// Change le montage (annulable). `kind` regroupe les petits changements qui se suivent.
    fn change(&mut self, e: Edit, kind: &'static str) {
        if e != self.edit {
            self.hist.commit(&self.edit, kind);
            self.edit = e;
        }
    }

    /// Images du montage, recalculées quand il change.
    fn refresh_frames(&mut self, an: &Media) {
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
    fn show(&mut self, ctx: &egui::Context, an: &Media, skip: Option<usize>) {
        match &an.kind {
            Kind::Gif(g) => self.show_gif(ctx, an, g, skip),
            Kind::Video(_) => self.show_video(ctx),
        }
    }

    /// Vidéo : pendant la lecture, l'image du lecteur ; à l'arrêt, l'image `cur`, décodée à part (la
    /// précédente reste affichée en attendant).
    fn show_video(&mut self, ctx: &egui::Context) {
        let Some(live) = self.live.as_mut() else { return };
        let tex = self.tex.get_or_insert_with(|| ctx.load_texture("video_edit", egui::ColorImage::new([1, 1], Color32::BLACK), egui::TextureOptions::LINEAR));
        if self.playing {
            if let Some(pl) = live.player.as_mut() {
                pl.keep_pic = true;
                if pl.tick(ctx, tex) {
                    if let Some(img) = pl.pic.take() {
                        live.pic.set(img);
                    }
                }
            }
            live.shown = None;
            return;
        }
        if let Some(img) = live.stills.take() {
            let img = Arc::new(img);
            live.pic.set(img.clone());
            // même taille : recopiée dans la texture existante
            if tex.size() == img.size {
                tex.set_partial([0, 0], egui::ImageData::Color(img), egui::TextureOptions::LINEAR);
            } else {
                tex.set(egui::ImageData::Color(img), egui::TextureOptions::LINEAR);
            }
            live.shown = live.stills.asked;
        }
        if live.shown != Some(self.cur) {
            live.stills.ask(self.cur);
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }

    fn show_gif(&mut self, ctx: &egui::Context, an: &Media, g: &Anim, skip: Option<usize>) {
        let src = self.cur.min(an.start.len() - 1);
        if !self.shown.as_ref().is_some_and(|s| s.0 == src) {
            let st = match self.shown.take() {
                Some((k, mut st)) if k + 1 == src => {
                    g.step(&mut st, src); // image suivante (lecture) : rien à recomposer
                    st
                }
                _ => g.state_at(src),
            };
            self.shown = Some((src, st));
        }
        // les annotations visibles à cette image, dessinées sur les pixels comme dans le fichier final
        let t = an.start[src];
        // (de la ligne du bas, derrière, à celle du haut, devant)
        let mut active: Vec<Note> = self.edit.notes.iter().enumerate().filter(|(i, n)| Some(*i) != skip && n.from <= t && t < n.to).map(|(_, n)| n.clone()).collect();
        active.sort_by_key(|n| std::cmp::Reverse(n.lane));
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

    /// Miniature d'une image de la source pour la frise (recadrée comme le montage), en cache. Une
    /// vidéo la décode à part : en attendant, elle est ajoutée à `want` avec l'écart permis `tol` (ms).
    #[allow(clippy::too_many_arguments)]
    fn thumb(&mut self, ctx: &egui::Context, an: &Media, src: usize, tol: u32, h: u32, budget: &mut u32, want: &mut Vec<video::ThumbAsk>) -> Option<egui::TextureId> {
        if self.thumbs_for != self.edit.crop {
            self.thumbs.clear();
            self.thumbs_for = self.edit.crop;
        }
        if let Some(t) = self.thumbs.get(&src) {
            return Some(t.id());
        }
        let Some(g) = an.gif() else {
            want.push((src, tol));
            return None;
        };
        if *budget == 0 {
            return None;
        }
        *budget -= 1;
        let st = g.state_at(src);
        let full = image::RgbaImage::from_raw(an.w as u32, an.h as u32, st.canvas).unwrap_or_default();
        Some(self.add_thumb(ctx, src, full, an.w as u32, h))
    }

    /// Range la miniature de l'image `src` : `img`, l'image entière (`src_w` : sa largeur dans la source,
    /// pour la recadrer), réduite à `h` pixels de haut.
    fn add_thumb(&mut self, ctx: &egui::Context, src: usize, img: image::RgbaImage, src_w: u32, h: u32) -> egui::TextureId {
        if self.thumbs.len() > 600 {
            self.thumbs.clear();
        }
        let img = match self.edit.crop {
            Some([x, y, w, hh]) => {
                // une miniature de vidéo est plus petite que la source : le recadrage à son échelle
                let k = img.width() as f32 / src_w.max(1) as f32;
                let (x, y) = ((x as f32 * k) as u32, (y as f32 * k) as u32);
                let (w, hh) = (((w as f32 * k).round() as u32).max(1), ((hh as f32 * k).round() as u32).max(1));
                image::imageops::crop_imm(&img, x.min(img.width() - 1), y.min(img.height() - 1), w, hh).to_image()
            }
            None => img,
        };
        let w = ((img.width() as f32 / img.height().max(1) as f32) * h as f32).round().max(1.0) as u32;
        let small = if img.height() > h { image::imageops::thumbnail(&img, w, h) } else { img };
        let ci = egui::ColorImage::from_rgba_unmultiplied([small.width() as usize, small.height() as usize], small.as_raw());
        let t = ctx.load_texture(format!("edit_thumb_{src}"), ci, egui::TextureOptions::LINEAR);
        let id = t.id();
        self.thumbs.insert(src, t);
        id
    }

    /// Chemin de la copie : « nom_edit.gif » (puis _edit2…), comme l'éditeur d'annotations.
    fn copy_path(&self) -> PathBuf {
        let stem = self.path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let ext = if self.video { "mp4" } else { "gif" };
        let mut p = self.path.with_file_name(format!("{stem}_edit.{ext}"));
        let mut n = 2;
        while p.exists() {
            p = self.path.with_file_name(format!("{stem}_edit{n}.{ext}"));
            n += 1;
        }
        p
    }

    /// Un nouveau fichier du même nom que la vidéo (« nom.gif », puis « nom_2.gif »…), dans le dossier de son
    /// type, ou à côté d'elle.
    fn beside(&self, cfg: &Config, kind: u8, ext: &str) -> PathBuf {
        let stem = self.path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        kinds::free(&kinds::dir_beside(Path::new(&cfg.save_dir), cfg.folder_per_kind, &self.path, kind), &stem, ext, None)
    }

    fn source(&self) -> Option<togif::Source> {
        let an = self.anim.as_ref()?;
        Some(togif::Source { path: self.src.clone(), start: Arc::new(an.start.clone()), delay: an.delay.clone(), t0: an.vinfo()?.t0, size: (an.w as u32, an.h as u32) })
    }

    /// Garde l'image affichée comme une capture (dans le format des captures), comme on la voit.
    fn keep_picture(&mut self) {
        let Some(src) = self.source() else { return };
        let cfg = Config::load();
        let jpg = cfg.format == "jpg";
        let (edit, k, dst) = (self.edit.clone(), self.cur, self.beside(&cfg, kinds::CAPTURE, if jpg { "jpg" } else { "png" }));
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            crate::common::thread_role("video picture");
            let r = togif::picture(&src, &edit, k).and_then(|img| {
                let ok = if jpg { save_jpeg(&img, &dst, cfg.jpg_quality) } else { save_png(&img, &dst, cfg.png_level) };
                ok.ok_or("write failed")?;
                make_thumb(&img, &thumb_path(&dst));
                Ok(dst)
            });
            let _ = tx.send(r);
        });
        self.error = None;
        self.pic_rx = Some(rx);
    }

    /// Ce qui sera dans le GIF : un morceau, ou tout le montage.
    fn gif_edit(&self, piece: Option<usize>) -> Edit {
        let mut edit = self.edit.clone();
        if let Some(p) = piece.and_then(|i| edit.pieces.get(i).copied()) {
            edit.pieces = vec![p];
        }
        edit
    }

    /// Lance l'export en GIF d'un morceau, ou de tout le montage.
    fn start_gif(&mut self, piece: Option<usize>) {
        let Some(src) = self.source() else { return };
        let edit = self.gif_edit(piece);
        let (width, fps, dst) = (self.gif_width, self.gif_fps, self.beside(&Config::load(), kinds::GIF, "gif"));
        self.export = Some((vexport::job("video to GIF", move |p, c| togif::write(&src, &edit, width, fps, &dst, p, c)), false, None));
        self.export_gif = true;
        self.export_cancel = None;
        self.error = None;
    }

    /// La fenêtre « Exporter en GIF » : ce qui y sera, sa largeur, ses images par seconde.
    fn gif_ui(&mut self, ctx: &egui::Context) {
        let Some(piece) = self.gif_ask else { return };
        let Some((w, h)) = self.anim.as_ref().map(|a| (a.w as u32, a.h as u32)) else { return };
        let acc = accent_of(&ctx.style().visuals);
        let [_, _, cw, ch] = self.edit.crop.unwrap_or([0, 0, w, h]);
        let ms = match piece.and_then(|i| self.edit.pieces.get(i)) {
            Some(&(a, b)) => b - a,
            None => self.edit.len(),
        };
        let ms = self.edit.out_ms(ms);
        self.gif_width = self.gif_width.clamp(16.min(cw), cw.max(1));
        let (mut width, mut fps) = (self.gif_width, self.gif_fps);
        let mut weight = std::mem::take(&mut self.gif_weight);
        weight.follow(ctx, self.auto_est, &self.gif_edit(piece), width, fps, || self.source());
        let (answer, dismissed) = crate::gallery::ui_kit::dialog(ctx, "video_to_gif", icons::GIF, acc, tr("Exporter en GIF"), true, |ui| {
            let weak = ui.visuals().weak_text_color();
            let what = if piece.is_some() { trf("Le morceau choisi sur la frise ({0}).", &[&fmt(ms)]) } else { trf("Tout le montage ({0}).", &[&fmt(ms)]) };
            ui.label(egui::RichText::new(what).color(weak));
            if ms > togif::MAX_MS {
                ui.label(egui::RichText::new(tr("Un GIF dure 60 secondes au maximum : seul le début sera gardé.")).color(weak));
            }
            ui.add_space(12.0);
            ui.label(crate::gallery::ui_kit::bold_text(tr("Largeur"), 14.0));
            ui.horizontal_wrapped(|ui| {
                for v in [320u32, 480, 640, 800, 960, 1280, 1600].into_iter().filter(|&v| v < cw) {
                    if chip(ui, width == v, "", &v.to_string()).clicked() {
                        width = v;
                    }
                }
            });
            ui.horizontal(|ui| {
                number(ui, egui::DragValue::new(&mut width).range(16.min(cw)..=cw.max(1)).suffix(" px"), &format!("{cw} px"));
                ui.label(egui::RichText::new(format!("× {} px", ((ch as f32 * width as f32 / cw.max(1) as f32).round() as u32).max(1))).color(weak));
            });
            ui.add_space(8.0);
            ui.label(crate::gallery::ui_kit::bold_text(tr("Images par seconde"), 14.0));
            ui.horizontal_wrapped(|ui| {
                for v in [10u32, 15, 20, 25] {
                    if chip(ui, fps == v, "", &v.to_string()).clicked() {
                        fps = v;
                    }
                }
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(egui::RichText::new(icons::WEIGHT).size(15.0).color(weak));
                ui.label(crate::gallery::ui_kit::bold_text(tr("Poids"), 14.0));
                match weight.bytes {
                    Some(b) => ui.label(format!("≈ {}", togif::about(b))),
                    None if weight.idle() => {
                        let r = ui.link(tr("Calculer"));
                        if r.clicked() {
                            weight.ask();
                        }
                        r
                    }
                    None => ui.label(egui::RichText::new(tr("calcul…")).color(weak)),
                };
            });
            ui.add_space(8.0);
            ui.label(egui::RichText::new(tr("Plus le GIF est large, fluide ou long, plus le fichier est lourd. Un GIF n'a pas de son.")).size(13.0).color(weak));
            ui.add_space(14.0);
            let mut answer = None;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if accent_pill(ui, icons::GIF, tr("Exporter")).clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
                    answer = Some(true);
                }
                if pill(ui, icons::CLOSE, tr("Annuler")).clicked() {
                    answer = Some(false);
                }
            });
            answer
        });
        (self.gif_width, self.gif_fps) = (width, fps);
        if answer.is_none() && !dismissed {
            self.gif_weight = weight; // (sinon la fenêtre se ferme : le calcul s'arrête)
        }
        match (answer, dismissed) {
            (Some(true), _) => {
                self.gif_ask = None;
                self.start_gif(piece);
            }
            (Some(false), _) | (None, true) => self.gif_ask = None,
            (None, false) => {}
        }
    }

    /// Vidéo : « Enregistrer » ou « Remplacer l'original ». Le format se choisit seulement s'il y a un
    /// choix (original en HEVC ou AV1, et un encodeur pour lui ici) ; sinon l'export part tout de suite.
    fn save_video(&mut self, replace: bool) {
        let Some(v) = self.anim.as_ref().and_then(|a| a.vinfo()) else { return };
        self.playing = false;
        self.error = None;
        if v.native && v.codec.is_some_and(|c| c != Codec::H264) {
            self.export_ask = Some((replace, v.default_codec()));
        } else {
            self.start_export(replace, v.default_codec());
        }
    }

    fn start_export(&mut self, replace: bool, codec: Codec) {
        let Some(an) = self.anim.clone() else { return };
        let Some(v) = an.vinfo() else { return };
        // la première fois que l'original est remplacé, il est mis de côté au lieu d'être écrasé : ses
        // lecteurs ici le lâchent le temps de l'export, puis le relisent là (l'éditeur reste ouvert)
        let keep = (replace && self.src == self.path).then(|| kept_path(&self.path));
        if keep.is_some() {
            self.live = None;
        }
        // le débit suit la taille de l'image (un peu moins vite qu'elle : une petite image demande plus
        // par pixel) et la vitesse (au ralenti, moins d'images par seconde ; en accéléré, des images qui
        // changent plus d'une à l'autre)
        let (ow, oh) = self.edit.out_size(an.w as u32, an.h as u32);
        let px = (ow as f64 * oh as f64 / (an.w as f64 * an.h as f64).max(1.0)).min(1.0);
        let sp = self.edit.speed as f64;
        let k = px.powf(0.75) * if sp < 1.0 { sp } else { sp.sqrt() };
        let rate = |r: u32| ((r as f64 * k) as u32).max(250_000);
        let plan = vexport::Plan {
            src: self.src.clone(),
            dst: if replace { self.path.clone() } else { self.copy_path() },
            pieces: self.edit.pieces.clone(),
            start: Arc::new(an.start.clone()),
            total: an.total,
            t0: v.t0,
            codec,
            bitrate: rate(v.rate_of(codec)),
            h264_bitrate: rate(v.rate_h264),
            clip: is_clip(&self.src),
            copy_audio: self.edit.speed == 1.0,
            frame: (an.w as u32, an.h as u32),
            crop: self.edit.crop,
            scale: self.edit.scale,
            speed: self.edit.speed,
            notes: self.edit.notes.clone(),
            sound: self.edit.sound.outputs(&self.cut_tracks[..self.n_tracks.min(8)], self.edit.speed != 1.0),
            keep: keep.clone(),
        };
        self.export = Some((vexport::start(plan), replace, keep));
        self.export_cancel = None;
    }

    /// Rouvre de quoi afficher et lire la vidéo (après un remplacement de l'original : depuis sa copie
    /// gardée de côté, ou depuis lui si l'export n'a pas abouti).
    fn reopen_live(&mut self) {
        let Some(an) = self.anim.clone() else { return };
        let Some(v) = an.vinfo() else { return };
        if self.live.is_some() {
            return;
        }
        let start = Arc::new(an.start.clone());
        let (stills, thumbs) = (video::Stills::open(&self.src, start.clone(), v.t0), video::Thumbs::open(&self.src, start, v.t0));
        self.live = Some(Live { stills, thumbs, player: Player::open(&self.src, 0.0), shown: None, vol: None, rate: None, tracks_set: false, sound: Sound::default(), ticked: usize::MAX, t0: v.t0, pic: Default::default(), painted: Default::default() });
        // la miniature et l'image affichées sont redemandées
        self.tex_key = None;
    }

    /// Les fenêtres de l'export d'une vidéo : le choix du format, puis la progression (avec « Annuler »).
    /// Renvoie le fichier écrit quand l'export est fini.
    fn export_ui(&mut self, ctx: &egui::Context) -> Option<PathBuf> {
        let acc = accent_of(&ctx.style().visuals);
        if let Some((replace, mut codec)) = self.export_ask {
            let v = self.anim.as_ref().and_then(|a| a.vinfo())?;
            let native = v.codec.unwrap_or(Codec::H264);
            let (answer, dismissed) = crate::gallery::ui_kit::dialog(ctx, "video_export_format", icons::VIDEO, acc, tr("Exporter la vidéo"), true, |ui| {
                ui.label(egui::RichText::new(trf("La vidéo d'origine est en {0}. Dans quel format l'enregistrer ?", &[&native.name()])).color(ui.visuals().weak_text_color()));
                ui.add_space(10.0);
                // une ligne par format : son nom et à quoi il sert (pas de poids estimé : trop incertain
                // pour une vidéo réencodée, le vrai poids se voit une fois enregistrée)
                for (c, what) in [(native, tr("Comme l'original : le plus léger")), (Codec::H264, tr("Lisible partout (téléphones, sites, logiciels)"))] {
                    let on = codec == c;
                    let r = egui::Frame::none()
                        .fill(if on { acc.gamma_multiply(0.16) } else { ui.visuals().widgets.inactive.weak_bg_fill })
                        .stroke(Stroke::new(1.5_f32, if on { acc } else { Color32::TRANSPARENT }))
                        .rounding(12.0)
                        .inner_margin(egui::Margin::symmetric(14.0, 10.0))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                // bouton radio : un rond, plein de la couleur d'accent quand c'est le choix
                                let (rr, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                                ui.painter().circle_stroke(rr.center(), 8.0, Stroke::new(1.5_f32, if on { acc } else { ui.visuals().weak_text_color() }));
                                if on {
                                    ui.painter().circle_filled(rr.center(), 4.5, acc);
                                }
                                ui.add_space(4.0);
                                ui.vertical(|ui| {
                                    // le nom, à quoi il sert dessous
                                    ui.label(crate::gallery::ui_kit::bold_text(c.name(), 14.5));
                                    ui.label(egui::RichText::new(what).color(ui.visuals().weak_text_color()));
                                });
                            });
                        })
                        .response
                        .interact(Sense::click());
                    if r.hovered() {
                        ctx.set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if r.clicked() {
                        codec = c;
                    }
                    ui.add_space(6.0);
                }
                ui.add_space(8.0);
                let mut answer = None;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if accent_pill(ui, icons::SAVE, tr("Exporter")).clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
                        answer = Some(true);
                    }
                    if pill(ui, icons::CLOSE, tr("Annuler")).clicked() {
                        answer = Some(false);
                    }
                });
                answer
            });
            match (answer, dismissed) {
                (Some(true), _) => {
                    self.export_ask = None;
                    self.start_export(replace, codec);
                }
                (Some(false), _) | (None, true) => self.export_ask = None,
                (None, false) => self.export_ask = Some((replace, codec)),
            }
        }
        let gif = self.export_gif;
        let failed = || if gif { tr("Échec de l'enregistrement du GIF (voir le journal)") } else { tr("Échec de l'export de la vidéo (voir le journal)") }.to_string();
        let (job, _, _) = self.export.as_ref()?;
        match job.rx.try_recv() {
            Ok(Ok(p)) if gif => {
                // le montage, lui, n'est pas enregistré
                (self.export, self.export_gif) = (None, false);
                self.wrote(&p);
                return Some(p);
            }
            Ok(Ok(p)) => {
                let keep = self.export.take().and_then(|e| e.2);
                // l'original a été mis de côté : c'est lui qu'on lit maintenant
                if let Some(k) = keep {
                    self.src = k;
                }
                self.reopen_live();
                self.saved_to(&p);
                return Some(p);
            }
            Ok(Err(e)) => {
                if e != vexport::CANCELLED {
                    self.error = Some(failed());
                }
                (self.export, self.export_gif) = (None, false);
                self.reopen_live();
                return None;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                (self.export, self.export_gif) = (None, false);
                self.error = Some(failed());
                self.reopen_live();
                return None;
            }
            Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(100)),
        }
        let k = job.progress.load(Ordering::Acquire) as f32 / 1000.0;
        let secs = job.started.elapsed().as_secs_f32();
        // temps restant : une fois l'export bien lancé
        let left = (k > 0.03 && secs > 2.0).then(|| secs / k * (1.0 - k));
        // annulé mais pas de réponse au bout de 4 s (Windows qui ne rend pas la main en finissant le
        // fichier) : on n'attend plus. L'export, s'il se termine plus tard, voit qu'il est annulé et ne
        // touche à rien (l'original reste en place)
        if self.export_cancel.is_some_and(|t| t.elapsed() > Duration::from_secs(4)) {
            log("video export: no answer 4 s after cancelling, no longer waited for");
            (self.export, self.export_gif) = (None, false);
            self.export_cancel = None;
            self.reopen_live();
            return None;
        }
        let cancelling = self.export_cancel.is_some();
        let mut cancel = false;
        let title = if cancelling { tr("Annulation…") } else if gif { tr("Enregistrement du GIF…") } else { tr("Export de la vidéo…") };
        crate::gallery::ui_kit::dialog(ctx, "video_export_progress", if gif { icons::GIF } else { icons::VIDEO }, acc, title, false, |ui| {
            ui.add_space(6.0);
            let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
            ui.painter().rect_filled(bar, 4.0, ui.visuals().widgets.inactive.weak_bg_fill);
            ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * k, bar.height())), 4.0, acc);
            ui.add_space(8.0);
            let mut line = format!("{} %", (k * 100.0) as u32);
            if let Some(l) = left {
                line += "  ·  ";
                line += &if l < 60.0 { trf("environ {0} s restantes", &[&(l.ceil() as u32).max(1)]) } else { trf("environ {0} min restantes", &[&(l / 60.0).ceil()]) };
            }
            ui.label(egui::RichText::new(line).color(ui.visuals().weak_text_color()));
            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // un vrai bouton (rempli), bien visible : c'est le seul de la fenêtre
                cancel = ui.add_enabled_ui(!cancelling, |ui| pill(ui, icons::CLOSE, tr("Annuler"))).inner.clicked();
            });
            None::<()>
        });
        if cancel {
            job.cancel();
            self.export_cancel = Some(Instant::now());
        }
        ctx.request_repaint_after(Duration::from_millis(250));
        None
    }

    /// La galerie se ferme : un export est arrêté proprement ; un GIF ou une image en train d'être
    /// enregistrés (c'est court) sont terminés.
    pub fn stop_work(&self) {
        if let Some((job, _, _)) = &self.export {
            job.stop();
        }
        for rx in [&self.saving, &self.pic_rx].into_iter().flatten() {
            let _ = rx.recv_timeout(Duration::from_secs(8));
        }
    }

    fn save(&mut self, replace: bool) {
        if self.video {
            self.save_video(replace);
            return;
        }
        self.error = None;
        let Some(an) = self.anim.clone().filter(|a| a.gif().is_some()) else { return };
        let edit = self.edit.clone();
        let target = if replace { self.path.clone() } else { self.copy_path() };
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            // écrit à côté, puis remplace : l'original reste intact si quelque chose échoue
            let tmp = crate::common::work_file(&target, "gif");
            let r = (|| -> Result<PathBuf, String> {
                let file = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
                let g = an.gif().ok_or("not a GIF")?;
                let (_, first) = g.render(&edit, std::io::BufWriter::new(file), &|| false)?;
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
    fn estimate(&mut self, ctx: &egui::Context, an: &Arc<Media>) {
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
        // vidéo : pas d'estimation. Le poids d'une vidéo réencodée dépend trop de l'encodeur (débit
        // constant ou non, images clés…) : une estimation fausse de 30 % renseigne mal. Seul le poids de
        // la vidéo qu'on modifie est montré
        if an.is_video() {
            self.est_for = Some(self.edit.clone());
            self.est = None;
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
            let r = an.gif().and_then(|g| g.render(&edit, Count(0), &|| flag.load(Ordering::Acquire) != gen).ok()).map(|(c, _)| c.0);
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
        // vidéo : le lecteur repart de cette image, avec le son
        let Some(an) = self.anim.clone() else { return };
        let Some(live) = self.live.as_mut() else { return };
        match live.player.as_mut() {
            Some(pl) if self.playing => {
                let t = live.t0 + an.start[self.cur] as f64 / 1000.0;
                // toujours sur l'image où le lecteur s'est arrêté : il repart de là, avec les images qu'il a
                // déjà décodées (sans revenir à l'image clé d'avant, des centaines d'images plus tôt)
                let next = an.start.get(self.cur + 1).map(|s| live.t0 + *s as f64 / 1000.0).unwrap_or(t + 0.1);
                let p = pl.pos();
                if !(p >= t - 0.006 && p < next) {
                    pl.seek_from(t, t - 0.0005);
                }
                pl.play();
                live.stills.flush(); // les images gardées pour l'arrêt ne servent plus
            }
            Some(_) => self.video_tick(&an), // le lecteur s'arrête
            None => self.playing = false, // pas de lecteur : la vidéo reste à l'arrêt
        }
    }

    /// Vidéo en lecture : la tête de lecture suit le lecteur, qui saute les passages enlevés et repart du
    /// début du montage à la fin. Arrêtée autrement (on s'est déplacé…), le lecteur s'arrête aussi.
    fn video_tick(&mut self, an: &Media) {
        let Some(live) = self.live.as_mut() else { return };
        let Some(pl) = live.player.as_mut() else { return };
        let v = if self.muted { 0.0 } else { self.vol as f32 / 100.0 };
        if live.vol != Some(v) {
            pl.set_volume(v);
            live.vol = Some(v);
        }
        if !live.tracks_set {
            for (k, v) in self.tvol.iter().enumerate().take(pl.audio_tracks()) {
                pl.set_track_volume(k, *v);
            }
            live.tracks_set = true;
            self.n_tracks = pl.audio_tracks();
            (0..8).for_each(|k| self.cut_tracks[k] = pl.track_muted(k));
        }
        // le son du fichier vient de changer : on l'entend (le casque choisit ensuite autre chose à écouter,
        // jusqu'au prochain changement : le dernier réglé des deux compte)
        if live.sound != self.edit.sound {
            live.sound = self.edit.sound;
            sound::listen(pl, &self.edit.sound, &mut self.tvol);
        }
        // la vitesse de lecture (que la vitesse finale règle aussi quand elle change)
        let rate = self.rate;
        if live.rate != Some(rate) {
            pl.set_rate(rate as f64);
            live.rate = Some(rate);
        }
        if !self.playing {
            if pl.playing() {
                pl.pause();
                // la tête de lecture sur l'image qu'on voit : le lecteur la montre quelques millisecondes
                // en avance, et l'image reculait d'un cran à la pause (sauf si on vient de se déplacer)
                if let Some(at) = pl.shown_at().filter(|_| self.cur == live.ticked) {
                    let k = frame_of(an, ((at - live.t0) * 1000.0).round().max(0.0) as u32 + 1);
                    if k.abs_diff(self.cur) <= 2 && self.edit.piece_at(an.start[k]).is_some() {
                        self.cur = k;
                    }
                }
            }
            return;
        }
        let t0 = live.t0;
        let t = ((pl.pos() - t0) * 1000.0).max(0.0).round() as u32;
        // fin de la vidéo : le lecteur s'est mis en pause tout seul
        let ended = !pl.playing();
        if ended || self.edit.piece_at(t).is_none() {
            // passage enlevé : au morceau suivant ; après le dernier, au début du montage
            let next = if ended { None } else { self.edit.pieces.iter().find(|p| p.0 > t).map(|p| p.0) };
            let k = frame_of(an, next.unwrap_or(self.edit.pieces[0].0));
            let secs = t0 + an.start[k] as f64 / 1000.0;
            pl.seek_from(secs, secs - 0.0005);
            pl.play();
            self.cur = k;
        } else {
            self.cur = frame_of(an, t);
        }
        live.ticked = self.cur;
    }

    /// Image suivante de la lecture (les passages enlevés sont sautés, le montage tourne en boucle).
    fn play_step(&mut self) {
        let p = self.pos_of(self.cur).map(|p| p + 1).unwrap_or_else(|| self.next_kept(self.cur));
        let p = if p >= self.frames.len() { 0 } else { p };
        self.cur = self.frames[p].src;
        self.next_at = Instant::now() + self.dur(p);
    }

    /// Durée d'affichage d'une image du montage, à la vitesse de lecture (que la vitesse finale règle
    /// aussi quand elle change).
    fn dur(&self, i: usize) -> Duration {
        let ms = self.frames.get(i).map(|f| f.dur).unwrap_or(100) as f32 / self.rate;
        Duration::from_millis(ms.max(10.0) as u64)
    }

    /// 5 s (`ms`) en arrière ou en avant dans le montage : les passages enlevés sont sautés, on passe
    /// d'un morceau gardé à l'autre. Pendant la lecture, elle continue de là.
    fn skip(&mut self, an: &Media, ms: i64) {
        let Some(last) = self.frames.last() else { return };
        // où on en est dans le montage (dans un passage enlevé : là où il reprend)
        let p = self.pos_of(self.cur).unwrap_or_else(|| self.next_kept(self.cur));
        let t = (self.frames[p].at as i64 + ms).clamp(0, last.at as i64);
        let q = self.frames.partition_point(|f| (f.at as i64) <= t).saturating_sub(1);
        self.jump_to(an, self.frames[q].src);
    }

    /// Va à l'image `k` de la source sans arrêter la lecture : elle continue de là.
    fn jump_to(&mut self, an: &Media, k: usize) {
        self.cur = k;
        if !self.playing {
            return;
        }
        match self.live.as_mut() {
            Some(live) => {
                if let Some(pl) = live.player.as_mut() {
                    let secs = live.t0 + an.start[k] as f64 / 1000.0;
                    pl.seek_from(secs, secs - 0.0005);
                }
            }
            None => self.next_at = Instant::now() + self.dur(self.pos_of(k).unwrap_or(0)),
        }
    }

    /// Couper à la tête de lecture ; le morceau qui commence là est choisi (Suppr l'enlève aussitôt).
    fn split(&mut self, an: &Media) {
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
            let unreadable = || if self.video { tr("Impossible de lire cette vidéo.") } else { tr("Impossible de lire ce GIF.") }.to_string();
            match rx.try_recv() {
                Ok(Ok(Loaded { media: an, player })) => {
                    self.edit = Edit::new(an.total);
                    self.tsize = (an.w as f32 / 30.0).clamp(14.0, 90.0).round();
                    if self.video {
                        self.width = (an.w as f32 / 300.0).clamp(4.0, 20.0).round();
                    }
                    self.view = (0.0, an.total.max(1) as f32);
                    if let Kind::Video(VInfo { t0, .. }) = an.kind {
                        let start = Arc::new(an.start.clone());
                        let (stills, thumbs) = (video::Stills::open(&self.src, start.clone(), t0), video::Thumbs::open(&self.src, start, t0));
                        log(&format!("video editor: {} frames, {} ms, {} x {}, sound {}", an.start.len(), an.total, an.w, an.h, if player.is_some() { "yes" } else { "no" }));
                        self.live = Some(Live { stills, thumbs, player, shown: None, vol: None, rate: None, tracks_set: false, sound: Sound::default(), ticked: usize::MAX, t0, pic: Default::default(), painted: Default::default() });
                    }
                    self.anim = Some(Arc::new(an));
                    self.loading = None;
                }
                Ok(Err(e)) => {
                    log(&format!("media editor: cannot read {}: {e}", self.path.display()));
                    self.error = Some(if e == "too big" { tr("Ce GIF est trop lourd pour être modifié ici.").to_string() } else { unreadable() });
                    self.loading = None;
                }
                Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(50)),
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.error = Some(unreadable());
                    self.loading = None;
                }
            }
        }
        // enregistrement terminé ?
        if let Some(rx) = &self.saving {
            match rx.try_recv() {
                Ok(Ok(p)) => {
                    // l'éditeur reste ouvert (le GIF est en mémoire : on continue sur l'original)
                    self.saving = None;
                    self.saved_to(&p);
                    exit = Exit::Saved(p);
                }
                Ok(Err(e)) => {
                    log(&format!("GIF editor: save failed: {e}"));
                    self.error = Some(tr("Échec de l'enregistrement du GIF (voir le journal)").to_string());
                    self.saving = None;
                }
                Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(50)),
                Err(mpsc::TryRecvError::Disconnected) => self.saving = None,
            }
        }
        // export d'une vidéo : ses fenêtres, et le fichier écrit quand il est fini
        if let Some(p) = self.export_ui(&ctx) {
            exit = Exit::Saved(p); // (le reste se dessine quand même : sinon la fenêtre restait vide)
        }
        // image gardée : écrite ?
        if let Some(rx) = &self.pic_rx {
            match rx.try_recv() {
                Ok(Ok(p)) => {
                    self.pic_rx = None;
                    self.wrote(&p);
                    exit = Exit::Saved(p);
                }
                Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(50)),
                r => {
                    log(&format!("video picture: failed: {}", r.ok().and_then(|r| r.err()).unwrap_or_default()));
                    self.error = Some(tr("Échec de l'enregistrement").to_string());
                    self.pic_rx = None;
                }
            }
        }
        self.gif_ui(&ctx);
        let busy = self.saving.is_some() || self.export.is_some();
        let ready = self.anim.is_some() && !busy;
        if let Some(an) = self.anim.clone() {
            self.refresh_frames(&an);
            self.estimate(&ctx, &an);
        }

        // ---------- barre du haut : outils … Enregistrer ----------
        let (mut save, mut confirm) = (None, false);
        let (is_video, mut do_picture, mut do_gif) = (self.video, false, false);
        let (mut do_delete, mut do_undo, mut do_redo, mut do_crop) = (false, false, false, false);
        let (w, h) = self.anim.as_ref().map(|a| (a.w as u32, a.h as u32)).unwrap_or((1, 1));
        let tools = ready && self.cropping.is_none();
        let (can_undo, can_redo) = (self.hist.can_undo(), self.hist.can_redo());
        let annot = self.annot;
        contained(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 8.0);
            // une mémoire de largeur par mode : la barre du montage et celle des annotations n'ont pas la
            // même longueur
            // et le même nombre de lignes pour les deux, quel que soit l'outil : celui de la plus longue
            let (l, r) = split_widths(ui, "gifedit_bar");
            let need = self.annot_width(ui, r).max(l + r + 16.0);
            // place prise sur la même ligne par les boutons de droite
            let aside = if need > ui.available_width() { 0.0 } else { 340.0 };
            split_row_of(
                ui,
                if annot { "gifedit_bar_annot" } else { "gifedit_bar" },
                need,
                |ui| {
                    // la même hauteur dans les deux modes, celle de la pilule des outils d'annotation : sinon
                    // l'image changeait de taille en entrant dans « Annoter » et en le quittant
                    ui.set_min_height(crate::annot::TOOLS_H);
                    // en mode Annoter, « Terminé » prend la place de « Fermer » (barre sur une seule ligne)
                    if self.annot {
                        ui.add_enabled_ui(tools, |ui| self.annot_tools(ui, aside));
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
                        do_crop = pill(ui, icons::CROP, tr("Recadrer")).on_hover_text(tr("Garder seulement une partie de l'image")).clicked();
                        // taille : pourcentages ou largeur en pixels (jamais plus grand que l'image recadrée) ;
                        // une vidéo : aussi les hauteurs standard (1080p, 720p, 480p) plus petites qu'elle
                        let video = self.video;
                        let (ow, oh) = out_size_of(&self.edit, (w, h), video);
                        let pct = (self.edit.scale * 100.0).round() as u32;
                        let [_, _, _, ch0] = self.edit.crop.unwrap_or([0, 0, w, h]);
                        let standard = HEIGHTS.iter().copied().find(|&hh| video && hh < ch0 && (ch0 as f32 * self.edit.scale - hh as f32).abs() < 1.0);
                        let label = if let Some(hh) = standard {
                            format!("{}  {} {hh}p", icons::RESIZE, tr("Taille"))
                        } else if [100, 75, 50, 25].contains(&pct) && (self.edit.scale * 100.0 - pct as f32).abs() < 0.01 {
                            format!("{}  {} {pct} %", icons::RESIZE, tr("Taille"))
                        } else {
                            format!("{}  {} {ow} × {oh}", icons::RESIZE, tr("Taille"))
                        };
                        dropdown(ui, &label, self.edit.scale != 1.0, |ui| {
                            ui.set_min_width(260.0);
                            let [_, _, cw, ch] = self.edit.crop.unwrap_or([0, 0, w, h]);
                            let mut scale = self.edit.scale;
                            if video && HEIGHTS.iter().any(|&hh| hh < ch) {
                                ui.horizontal(|ui| {
                                    for hh in HEIGHTS.into_iter().filter(|&hh| hh < ch) {
                                        let on = (ch as f32 * scale - hh as f32).abs() < 1.0;
                                        if ui.selectable_label(on, format!("{hh}p")).clicked() {
                                            scale = hh as f32 / ch as f32;
                                        }
                                    }
                                });
                            }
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
                                if number(ui, egui::DragValue::new(&mut px).range(8..=cw.max(8)).suffix(" px"), &format!("{} px", cw.max(8))).changed() {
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
                        if self.video && self.n_tracks > 0 {
                            self.sound_menu(ui);
                        }
                        let tip = if self.video { tr("Texte, flèches, formes, flou… sur un passage de la vidéo, et sa vitesse finale") } else { tr("Texte, flèches, formes, flou… sur tout le GIF ou un passage, et sa vitesse finale") };
                        if pill(ui, icons::ANNOTATE, tr("Annoter")).on_hover_text(tip).clicked() {
                            self.annot = true;
                            // d'abord choisir et déplacer ; l'outil d'avant ne revient pas tout seul
                            self.tool = ATool::Select;
                            self.playing = false;
                        }
                    });
                },
                |ui| {
                    ui.add_enabled_ui(tools, |ui| {
                        // comme l'éditeur d'annotations : annuler et rétablir à droite, avant Enregistrer
                        do_undo = icon_pill(ui, icons::UNDO, can_undo).on_hover_text(tr("Annuler (Ctrl+Z)")).clicked();
                        do_redo = icon_pill(ui, icons::REDO, can_redo).on_hover_text(tr("Rétablir (Ctrl+Y)")).clicked();
                        if accent_pill(ui, icons::SAVE, tr("Enregistrer")).on_hover_text(tr("Enregistre une copie modifiée (l'original est conservé)")).clicked() {
                            save = Some(false);
                        }
                        // « Plus » en icône seule : la barre tient sur une ligne avec « Annoter »
                        dropdown(ui, icons::MORE, false, |ui| {
                            if is_video {
                                if menu_item(ui, icons::CAMERA, tr("Enregistrer l'image affichée"), false, "").on_hover_text(tr("Enregistre l'image affichée sous forme de capture, avec le recadrage et les annotations")).clicked() {
                                    do_picture = true;
                                    close_dropdown(ui);
                                }
                                if menu_item(ui, icons::GIF, tr("Exporter en GIF…"), false, "").on_hover_text(tr("Le morceau choisi sur la frise, ou tout le montage")).clicked() {
                                    do_gif = true;
                                    close_dropdown(ui);
                                }
                                ui.separator();
                            }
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
        if do_picture {
            self.playing = false;
            self.pic_ask = true;
        }
        if do_gif {
            self.playing = false;
            self.gif_ask = Some(self.sel.filter(|_| self.edit.pieces.len() > 1));
        }
        if self.close_ask {
            let lines = [tr("Les modifications non enregistrées seront perdues."), tr("Pour les garder, clique d'abord sur « Enregistrer ».")];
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
            let first = if self.video { tr("La vidéo d'origine sera remplacée par la version modifiée.") } else { tr("Le GIF d'origine sera remplacé par la version modifiée.") };
            let lines = [first, tr("C'est définitif. Pour garder l'original, utilise plutôt « Enregistrer ».")];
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
            // chargement, ou fichier illisible
            let (area, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
            let loading = if self.video { tr("Chargement de la vidéo…") } else { tr("Chargement du GIF…") };
            let msg = self.error.clone().unwrap_or_else(|| loading.to_string());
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
            self.cropping = Some(Cropping { rect: [x as f32, y as f32, cw as f32, ch as f32], grab: None, ratio: None });
        }
        self.refresh_frames(&an);
        // la vitesse finale vient de changer (réglée, annulée ou rétablie) : la lecture la prend ; la
        // vitesse de lecture réglée ensuite la remplace (la dernière réglée des deux compte)
        if self.edit.speed != self.seen_speed {
            self.seen_speed = self.edit.speed;
            self.rate = self.edit.speed;
        }
        let n = self.frames.len();
        let n_src = an.start.len();
        let (first, last) = (self.frames.first().map(|f| f.src).unwrap_or(0), self.frames.last().map(|f| f.src).unwrap_or(0));

        // lecture en boucle du montage (une vidéo : par son lecteur)
        if an.is_video() {
            self.video_tick(&an);
            // (la lecture vient de s'arrêter : la tête de lecture est sur l'image qu'on voyait)
            if std::mem::take(&mut self.pic_ask) && self.pic_rx.is_none() {
                self.keep_picture();
            }
        } else {
            if self.playing && Instant::now() >= self.next_at {
                self.play_step();
            }
            if self.playing {
                ctx.request_repaint_after(self.next_at.saturating_duration_since(Instant::now()));
            }
        }

        // clavier, façon logiciel de montage
        if ready && !ctx.wants_keyboard_input() && !self.confirm && !self.close_ask && self.export_ask.is_none() && self.gif_ask.is_none() {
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
                // M : couper ou remettre le son d'une vidéo (comme dans la visionneuse)
                if self.video && k(Key::M) && !cmd {
                    self.muted = !self.muted;
                    if !self.muted && self.vol == 0 {
                        self.vol = 50;
                    }
                    self.vol_out = Some((self.vol, self.muted, true));
                }
                // J / L : 5 s en arrière / en avant (comme dans la visionneuse)
                if !cmd && (k(Key::J) || k(Key::L)) {
                    self.skip(&an, if k(Key::J) { -5000 } else { 5000 });
                }
                // ← → : image par image dans toute la source ; Début / Fin : première et dernière image gardées
                if k(Key::Home) {
                    self.jump_to(&an, first); // la lecture continue depuis le début
                } else if k(Key::ArrowLeft) || k(Key::ArrowRight) || k(Key::End) {
                    self.playing = false;
                    self.cur = if k(Key::End) {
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
        // boutons de lecture (avec les infos et le poids de chaque côté), frise et barres des annotations
        // (et leurs espacements) : une hauteur fixe, la place des annotations comprise (l'image ne
        // rétrécit pas quand on en ajoute)
        let bottom = 206.0 + self.lanes_height();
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
            if self.video {
                self.paint_notes(ui, &an, r, s, pos2(x as f32, y as f32), skip);
            }
            // image d'un passage enlevé : assombrie, pour voir ce qu'on récupérerait
            if self.pos_of(self.cur).is_none() {
                ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(150));
                let g = ui.painter().layout_no_wrap(tr("Passage supprimé").to_string(), FontId::proportional(14.0), Color32::WHITE);
                let tag = Rect::from_center_size(r.center(), g.size() + vec2(24.0, 12.0));
                ui.painter().rect_filled(tag, 14.0, Color32::from_black_alpha(190));
                ui.painter().galley(tag.center() - g.size() / 2.0, g, Color32::WHITE);
            }
            if self.annot && ready {
                self.notes_ui(ui, &an, &aresp, area, r, s, pos2(x as f32, y as f32));
            }
        }
        if self.saving.is_some() {
            ui.painter().text(area.center_bottom() - vec2(0.0, 16.0), Align2::CENTER_CENTER, tr("Enregistrement du GIF…"), FontId::proportional(14.0), ui.visuals().text_color());
            ctx.request_repaint_after(Duration::from_millis(100));
        }

        // ---------- boutons de lecture, et de chaque côté les infos et le poids ----------
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 60.0), Sense::hover());
        let (go, bar) = self.transport(ui, row, &an, ready && self.cropping.is_none());
        self.info_and_weight(ui, row, bar, n, out_size_of(&self.edit, (w, h), self.video));
        if let Some(go) = go {
            // image par image ou à la fin : la lecture s'arrête ; au début ou de 5 s : elle continue de là
            if matches!(go, Go::Prev | Go::Next | Go::End) {
                self.playing = false;
            }
            match go {
                Go::Start => self.jump_to(&an, first),
                Go::Back5 => self.skip(&an, -5000),
                Go::Prev => self.cur = self.cur.saturating_sub(1),
                Go::Play => self.toggle_play(),
                Go::Next => self.cur = (self.cur + 1).min(n_src - 1),
                Go::Fwd5 => self.skip(&an, 5000),
                Go::End => self.cur = last,
            }
        }

        // ---------- frise ----------
        ui.add_space(4.0);
        if self.timeline(ui, &an, ready && self.cropping.is_none()) {
            self.split(&an);
        }
        if backdrop.clicked() && ready {
            self.click_away(&an);
        }
        exit
    }

    /// Valide le recadrage en cours.
    fn apply_crop(&mut self, w: u32, h: u32) {
        let Some(c) = self.cropping.take() else { return };
        let [x, y, cw, ch] = c.rect;
        let r = [x.round().max(0.0) as u32, y.round().max(0.0) as u32, cw.round().max(1.0) as u32, ch.round().max(1.0) as u32];
        let mut r = [r[0].min(w - 1), r[1].min(h - 1), r[2].min(w - r[0].min(w - 1)), r[3].min(h - r[1].min(h - 1))];
        // vidéo : en nombres pairs (ce que les encodeurs demandent)
        if self.video {
            r = [r[0] & !1, r[1] & !1, (r[2] & !1).max(16), (r[3] & !1).max(16)];
            r[2] = r[2].min((w - r[0]) & !1);
            r[3] = r[3].min((h - r[1]) & !1);
        }
        let mut e = self.edit.clone();
        e.crop = if r == [0, 0, w, h] { None } else { Some(r) };
        self.change(e, "crop");
    }

    /// Recadrage : l'image entière, le rectangle gardé (le reste assombri), ses poignées et sa taille.
    fn crop_ui(&mut self, ui: &mut egui::Ui, area: Rect, an: &Media) {
        let (w, h) = (an.w as f32, an.h as f32);
        let s = ((area.width() - 24.0) / w).min((area.height() - 76.0) / h).clamp(0.01, 2.0);
        let img = Rect::from_center_size(area.center() + vec2(0.0, 24.0), vec2(w, h) * s);
        if let Some(t) = &self.tex {
            ui.painter().image(t.id(), img, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            if self.video {
                self.paint_notes(ui, an, img, s, pos2(0.0, 0.0), None);
            }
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
            // là où le bouton a été enfoncé (le glisser ne démarre que quelques pixels plus loin : une
            // poignée prise au bord serait sinon manquée)
            if let Some(p) = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()) {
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
            // proportions imposées : un coin suit la souris en gardant le format (le coin opposé ne
            // bouge pas) ; un bord fait suivre l'autre dimension, centrée ; toujours dans l'image
            if let (Some((rw, rh)), true) = (c.ratio, g != 0) {
                let r = rw as f32 / rh as f32;
                let [px, py, pw, ph] = r0;
                match g {
                    1 | 3 | 5 | 7 => {
                        let anchor = match g {
                            1 => (px + pw, py + ph),
                            3 => (px, py + ph),
                            7 => (px + pw, py),
                            _ => (px, py),
                        };
                        let moving = match g {
                            1 => (px, py),
                            3 => (px + pw, py),
                            7 => (px, py + ph),
                            _ => (px + pw, py + ph),
                        };
                        let (dx, dy) = (moving.0 + d.x - anchor.0, moving.1 + d.y - anchor.1);
                        let (sx, sy) = (if dx < 0.0 { -1.0 } else { 1.0 }, if dy < 0.0 { -1.0 } else { 1.0 });
                        let (mut wv, mut hv) = (dx.abs(), dy.abs());
                        if wv / r >= hv {
                            hv = wv / r;
                        } else {
                            wv = hv * r;
                        }
                        let maxw = if sx > 0.0 { w - anchor.0 } else { anchor.0 };
                        let maxh = if sy > 0.0 { h - anchor.1 } else { anchor.1 };
                        let k = (maxw / wv.max(1e-3)).min(maxh / hv.max(1e-3)).min(1.0);
                        (wv, hv) = (wv * k, hv * k);
                        x0 = if sx > 0.0 { anchor.0 } else { anchor.0 - wv };
                        y0 = if sy > 0.0 { anchor.1 } else { anchor.1 - hv };
                        (x1, y1) = (x0 + wv, y0 + hv);
                    }
                    2 | 6 => {
                        // hauteur tirée, le bord opposé fixe ; largeur au format, centrée
                        let (top, bottom) = (py, py + ph);
                        let mut hv = if g == 2 { (bottom - (py + d.y)).clamp(0.0, bottom) } else { (bottom + d.y - top).clamp(0.0, h - top) };
                        let mut wv = hv * r;
                        if wv > w {
                            (wv, hv) = (w, w / r);
                        }
                        let cx = (px + pw / 2.0 - wv / 2.0).clamp(0.0, w - wv);
                        (x0, x1) = (cx, cx + wv);
                        (y0, y1) = if g == 2 { (bottom - hv, bottom) } else { (top, top + hv) };
                    }
                    4 | 8 => {
                        // largeur tirée, le bord opposé fixe ; hauteur au format, centrée
                        let (left, right) = (px, px + pw);
                        let mut wv = if g == 8 { (right - (px + d.x)).clamp(0.0, right) } else { (right + d.x - left).clamp(0.0, w - left) };
                        let mut hv = wv / r;
                        if hv > h {
                            (wv, hv) = (h * r, h);
                        }
                        let cy = (py + ph / 2.0 - hv / 2.0).clamp(0.0, h - hv);
                        (y0, y1) = (cy, cy + hv);
                        (x0, x1) = if g == 8 { (right - wv, right) } else { (left, left + wv) };
                    }
                    _ => {}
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
        // en haut : Valider · les formats (libre, 16:9…) · Tout · Annuler
        let bar = Rect::from_min_size(pos2(area.center().x - 340.0, area.min.y + 2.0), vec2(680.0, 42.0)).intersect(area);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(bar).layout(egui::Layout::left_to_right(egui::Align::Center)));
        child.spacing_mut().item_spacing = vec2(8.0, 0.0);
        let (an_w, an_h) = (an.w as f32, an.h as f32);
        if accent_pill(&mut child, icons::CHECK, tr("Valider")).on_hover_text(tr("Entrée")).clicked() {
            self.apply_crop(an.w as u32, an.h as u32);
            return;
        }
        let Some(c) = self.cropping.as_mut() else { return };
        let mut ratio = c.ratio;
        let options: Vec<(Option<(u32, u32)>, &str)> = RATIOS.iter().map(|&(r, l)| (r, if r.is_none() { tr("Libre") } else { l })).collect();
        if crate::gallery::form::segmented(&mut child, &mut ratio, &options) {
            c.ratio = ratio;
            // un format choisi : le plus grand rectangle à ce format, là où était le rectangle
            if let Some((rw, rh)) = ratio {
                let center = pos2(c.rect[0] + c.rect[2] / 2.0, c.rect[1] + c.rect[3] / 2.0);
                c.rect = fit_ratio(rw as f32 / rh as f32, (an_w, an_h), center);
            }
        }
        if pill(&mut child, icons::CROP, tr("Tout")).on_hover_text(tr("Toute l'image")).clicked() {
            c.rect = [0.0, 0.0, an_w, an_h];
            c.ratio = None;
        }
        if pill(&mut child, icons::CLOSE, tr("Annuler")).on_hover_text(tr("Échap")).clicked() {
            self.cropping = None;
        }
    }

    /// Boutons de lecture, en pilule centrée dans `row` (une vidéo : avec son volume). Renvoie le bouton
    /// cliqué.
    fn transport(&mut self, ui: &mut egui::Ui, row: Rect, an: &Media, ready: bool) -> (Option<Go>, Rect) {
        let v = ui.visuals().clone();
        let (text, fill) = (v.text_color(), v.widgets.inactive.weak_bg_fill);
        let acc = accent_of(&v);
        let now = self.edit.to_edit_time(an.start[self.cur.min(an.start.len() - 1)]);
        // le temps à la vitesse de lecture (celle des deux réglée en dernier) : il avance comme une montre ;
        // la durée du fichier enregistré, à la vitesse finale, est à gauche
        let at = |ms: u32| (ms as f32 / self.rate.max(0.01)).round() as u32;
        // (calé à droite sur la largeur de la durée : sinon la barre, centrée, bougerait à 10:00)
        let total = fmt(at(self.edit.len()));
        let time = format!("{:>1$} / {total}", fmt(at(now)), total.len());
        let tw = ui.painter().layout_no_wrap(time.clone(), FontId::monospace(13.0), text).size().x;
        let (b, play, gap, pad) = (36.0, 44.0, 6.0, 8.0);
        // vidéo : le bouton muet et le curseur de volume après le temps (et avant, les pistes audio s'il y
        // en a plusieurs)
        let n_tracks = self.live.as_ref().and_then(|l| l.player.as_ref()).map(|p| p.audio_tracks()).unwrap_or(0);
        let tracks_w = if an.is_video() && n_tracks > 1 { 34.0 } else { 0.0 };
        let sound = if an.is_video() { 16.0 + 35.0 + crate::gallery::vplayer::VOLUME_W + 8.0 + tracks_w } else { 0.0 };
        // la vitesse de lecture, après le temps
        let rate_w = 52.0;
        let w = pad * 2.0 + b * 6.0 + play + gap * 7.0 + tw + 14.0 + rate_w + sound;
        let bar = Rect::from_center_size(row.center(), vec2(w, 52.0));
        let p = ui.painter();
        p.rect_filled(bar, 26.0, fill);
        p.rect_stroke(bar, 26.0, v.widgets.noninteractive.bg_stroke);
        let play_icon = if self.playing { icons::PAUSE } else { icons::PLAY };
        let buttons = [
            (Go::Start, icons::SKIP_BACK, tr("Aller au début (touche Début)"), b),
            (Go::Back5, icons::CHEVRONS_LEFT, tr("5 s en arrière (J)"), b),
            (Go::Prev, icons::PREV, tr("Image précédente (←)"), b),
            (Go::Play, play_icon, if self.playing { tr("Pause (Espace)") } else { tr("Lecture (Espace)") }, play),
            (Go::Next, icons::NEXT, tr("Image suivante (→)"), b),
            (Go::Fwd5, icons::CHEVRONS_RIGHT, tr("5 s en avant (L)"), b),
            (Go::End, icons::SKIP_FWD, tr("Aller à la fin (touche Fin)"), b),
        ];
        let mut x = bar.left() + pad;
        let mut out = None;
        for (go, icon, tip, size) in buttons {
            let r = Rect::from_center_size(pos2(x + size / 2.0, bar.center().y), vec2(size, size));
            x += size + gap;
            let resp = ui.interact(r, ui.id().with(("gif_transport", go as u8)), if ready { Sense::click() } else { Sense::hover() });
            let hov = ui.ctx().animate_bool_with_time(resp.id.with("h"), ready && resp.hovered(), crate::motion::t(0.12));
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
        let tr_rect = ui.painter().text(pos2(x + 2.0, bar.center().y), Align2::LEFT_CENTER, time, FontId::monospace(13.0), text);
        if self.rate != self.edit.speed {
            ui.interact(tr_rect, ui.id().with("clock"), Sense::hover()).on_hover_text(tr("Temps à la vitesse de lecture ; la durée du fichier enregistré est à gauche"));
        }
        // vitesse de lecture dans l'éditeur : pour regarder plus vite ou plus lentement (le fichier garde
        // la sienne, la vitesse finale ; elle règle aussi celle-ci quand elle change)
        let rr = Rect::from_center_size(pos2(x + tw + 12.0 + rate_w / 2.0, bar.center().y), vec2(rate_w, 30.0));
        let p = ui.painter().clone();
        let id = ui.id().with("gif_rate");
        crate::gallery::vplayer::rate_pill(ui, &p, rr, id, &mut self.rate, ready, tr("Vitesse de lecture dans l'éditeur, pour regarder plus vite ou plus lentement (le fichier garde sa vitesse)"));
        if sound > 0.0 {
            // le fond du curseur se voit sur la pilule, quel que soit le thème
            let none = self.live.as_ref().and_then(|l| l.player.as_ref()).and_then(crate::gallery::vplayer::no_sound);
            let (changed, commit) = crate::gallery::vplayer::volume_control(ui, &p, bar.center().y, bar.right() - pad - 10.0, text.gamma_multiply(0.22), &mut self.vol, &mut self.muted, none);
            if changed || commit {
                self.vol_out = Some((self.vol, self.muted, commit));
            }
            // pistes audio (avec les pistes séparées) : le bouton, avant le son, et leur fenêtre au-dessus
            if tracks_w > 0.0 {
                let mute_left = bar.right() - pad - 10.0 - crate::gallery::vplayer::VOLUME_W - 20.0 - 15.0;
                let tb = pos2(mute_left - 4.0 - 15.0, bar.center().y);
                if self.tracks_open {
                    p.circle_filled(tb, 15.0, v.widgets.hovered.weak_bg_fill);
                }
                if crate::gallery::vplayer::round_btn(ui, &p, tb, "edit_tracks", icons::HEADPHONES, tr("Pistes audio")).clicked() && ready {
                    self.tracks_open = !self.tracks_open;
                }
                if self.tracks_open {
                    if let Some(pl) = self.live.as_mut().and_then(|l| l.player.as_mut()) {
                        // dans une fenêtre à part, par-dessus le reste (la frise et les barres d'annotations
                        // sous elle ne prennent pas ses clics)
                        let screen = ui.ctx().screen_rect();
                        let menu = crate::gallery::vplayer::track_menu_rect(screen, tb, 26.0, pl.audio_tracks());
                        let (tvol, open) = (&mut self.tvol, &mut self.tracks_open);
                        egui::Area::new(ui.id().with("edit_tracks_menu")).order(egui::Order::Foreground).movable(false).fixed_pos(menu.min).show(ui.ctx(), |ui| {
                            ui.set_min_size(menu.size());
                            let p = ui.painter().clone();
                            crate::gallery::vplayer::track_menu(ui, &p, &v, acc, screen, tb, 26.0, pl, tvol, open);
                        });
                    }
                }
            }
        }
        (out, bar)
    }

    /// De chaque côté des boutons de lecture : à gauche la durée, le nombre d'images et la taille du
    /// résultat (et dessous, le résultat du dernier enregistrement ou son échec), à droite son poids
    /// estimé. Plus court quand la place manque, le détail au survol. (Ils étaient sur une ligne à eux,
    /// sous les boutons : la place va à l'image.)
    fn info_and_weight(&mut self, ui: &mut egui::Ui, row: Rect, bar: Rect, n: usize, (ow, oh): (u32, u32)) {
        let v = ui.visuals().clone();
        let weak = v.weak_text_color();
        let font = FontId::proportional(13.5);
        let width = |t: &str| ui.painter().layout_no_wrap(t.to_string(), font.clone(), weak).size().x;
        // ----- à gauche -----
        let left = Rect::from_min_max(pos2(row.left() + 4.0, bar.top()), pos2(bar.left() - 16.0, bar.bottom()));
        if left.width() > 24.0 {
            let dur = fmt(self.edit.out_ms(self.edit.len()));
            let full = trf("{0}  ·  {1} images  ·  {2} × {3}", &[&dur, &n, &ow, &oh]);
            let info = [full.clone(), format!("{dur}  ·  {ow} × {oh}"), dur.clone()].into_iter().find(|t| width(t) <= left.width()).unwrap_or_default();
            // le dernier enregistrement (tant que le montage n'a pas changé depuis), ou son échec
            let status = if let Some(e) = &self.error {
                Some((format!("{}  {e}", icons::ALERT), v.error_fg_color))
            } else {
                self.notice.as_ref().filter(|n| n.0 == self.edit).map(|(_, n)| (format!("{}  {n}", icons::SUCCESS), v.text_color()))
            };
            let p = ui.painter_at(left);
            let y = if status.is_some() { left.center().y - 10.0 } else { left.center().y };
            p.text(pos2(left.left(), y), Align2::LEFT_CENTER, &info, font.clone(), weak);
            if let Some((t, c)) = &status {
                p.text(pos2(left.left(), y + 20.0), Align2::LEFT_CENTER, t, FontId::proportional(13.0), *c);
            }
            let tip = match &status {
                Some((t, _)) => format!("{full}\n{t}"),
                None => full,
            };
            ui.interact(left, ui.id().with("gifedit_info"), Sense::hover()).on_hover_text(tip);
        }
        // ----- à droite : le poids -----
        let right = Rect::from_min_max(pos2(bar.right() + 16.0, bar.top()), pos2(row.right() - 4.0, bar.bottom()));
        if right.width() > 24.0 && self.video {
            // vidéo : seulement le poids de la vidéo qu'on modifie (le poids d'une vidéo réencodée se
            // devine mal ; celui du fichier enregistré se voit dans la galerie)
            let orig = human(self.orig);
            let options = [format!("{}  {} {orig}", icons::WEIGHT, tr("Poids")), format!("{}  {orig}", icons::WEIGHT), icons::WEIGHT.to_string()];
            let txt = options.into_iter().find(|t| width(t) <= right.width()).unwrap_or_else(|| icons::WEIGHT.to_string());
            let tip = format!("{}\n{orig}", tr("Poids de la vidéo d'origine"));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(right).layout(egui::Layout::right_to_left(egui::Align::Center)));
            child.label(egui::RichText::new(txt).font(font.clone()).color(weak)).on_hover_text(tip);
        } else if right.width() > 24.0 {
            // à la demande et pas encore calculé : « Calculer » à la place du résultat
            let ask = !self.auto_est && self.est.is_none() && self.est_rx.is_none() && self.est_for.as_ref() != Some(&self.edit);
            let after = match self.est {
                _ if ask => String::new(),
                Some(b) => format!("≈ {}", human(b)),
                None => tr("calcul…").to_string(),
            };
            let orig = human(self.orig);
            let link = tr("Calculer");
            let room = right.width() - if ask { width(link) + 8.0 } else { 0.0 };
            let options = [format!("{}  {} {orig} → {after}", icons::WEIGHT, tr("Poids")), format!("{}  {orig} → {after}", icons::WEIGHT), format!("{}  {after}", icons::WEIGHT)];
            let txt = options.into_iter().find(|t| width(t) <= room).unwrap_or_else(|| icons::WEIGHT.to_string());
            let tip = tr("Poids du GIF d'origine, et poids estimé du GIF modifié");
            let calc_tip = tr("Calcule le poids du GIF modifié");
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(right).layout(egui::Layout::right_to_left(egui::Align::Center)));
            child.spacing_mut().item_spacing.x = 8.0;
            if ask && child.link(link).on_hover_text(calc_tip).clicked() {
                self.est_ask = true;
            }
            child.label(egui::RichText::new(txt).font(font.clone()).color(weak)).on_hover_text(format!("{tip}\n{orig} → {}", if ask { "?" } else { after.as_str() }));
        }
    }

    /// Frise façon éditeur de montage : toute la source en miniatures, les morceaux gardés encadrés et
    /// les passages enlevés grisés (toujours visibles, pour pouvoir les récupérer). Le morceau choisi
    /// a deux poignées à tirer ; « Couper » est posé sur la tête de lecture. En dessous, la règle : un
    /// trait par image et le temps. Clic ou glisser pour se déplacer (aimanté aux bords des morceaux),
    /// Ctrl + molette pour zoomer, molette pour faire défiler. Renvoie vrai si « Couper » a été cliqué.
    fn timeline(&mut self, ui: &mut egui::Ui, an: &Media, ready: bool) -> bool {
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
                let n_lanes = self.lane_view().0;
                if lanes.expand2(vec2(16.0, 0.0)).contains(p) && n_lanes > LANES_SHOWN {
                    // au-dessus des barres d'annotations (plus de lignes qu'il n'en tient) : faire défiler les lignes
                    if scroll.y.abs() > 0.5 {
                        let max = n_lanes - LANES_SHOWN;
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
            let hov = ctx.animate_bool_with_time(r.id.with("h"), r.hovered(), crate::motion::t(0.12));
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
                    Some(Drag::Scroll(_)) => CursorIcon::Default,
                    None if on_bar == Some(true) => CursorIcon::ResizeHorizontal,
                    None if on_bar == Some(false) => CursorIcon::Grab,
                    None if lanes.contains(p) => CursorIcon::Default,
                    None if on_knob(p) => CursorIcon::Grab,
                    None if grip_at(&self.edit, self.sel, p).is_some() => CursorIcon::ResizeHorizontal,
                    None => CursorIcon::PointingHand,
                };
                ctx.set_cursor_icon(icon);
            }
            // un appui sur « Couper » n'est pas pour la frise (sinon la tête de lecture irait sous la
            // bulle, et la coupe avec)
            let on_bubble = |p: Pos2| bubble.as_ref().is_some_and(|b| b.0.contains(p));
            if pressed && resp.hovered() {
                if let Some(p) = pos.filter(|&p| !on_bubble(p)) {
                    // la lecture s'arrête le temps du glisser ; pour la tête de lecture, elle reprend après
                    let was = self.playing;
                    self.playing = false;
                    if let Some(thumb) = self.lane_scrollbar(lanes).filter(|(rail, _)| rail.expand2(vec2(3.0, 0.0)).contains(p)).map(|(_, t)| t) {
                        // la barre de défilement des lignes : on attrape le curseur (ailleurs sur le rail,
                        // il y saute)
                        let grab = if thumb.contains(p) { p.y - thumb.top() } else { thumb.height() / 2.0 };
                        self.drag = Some(Drag::Scroll(grab));
                    } else if lanes.contains(p) {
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
                            self.drag = Some(Drag::Bar(i, part, t_of(p.x) - from as f32, p.y - r.top(), self.edit.clone()));
                            self.select_note(i, an);
                        } else {
                            self.nsel = None; // clic dans le vide : plus rien de choisi
                        }
                    } else {
                        self.drag = Some(match grip_at(&self.edit, self.sel, p) {
                            Some((i, left)) if !on_knob(p) => Drag::Edge(i, left, self.edit.clone(), head),
                            _ => {
                                self.resume = was;
                                Drag::Seek
                            }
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
                (Some(Drag::Edge(i, left, _, head0)), Some(p)) if down => {
                    let (i, left, head0) = (*i, *left, *head0);
                    let (lo, hi) = self.edit.edge_range(i, left, an.total);
                    // sur le bord d'image le plus proche, ou sur la tête de lecture (là où elle était avant
                    // le glisser) si elle est tout près
                    let mut t = if (x_of(head0 as f32) - p.x).abs() <= 8.0 { head0 } else { boundary(an, t_of(p.x)) };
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
                (Some(Drag::Scroll(grab)), Some(p)) if down => {
                    if let Some((rail, thumb)) = self.lane_scrollbar(lanes) {
                        let max = self.lane_view().0 - LANES_SHOWN;
                        let f = (p.y - grab - rail.top()) / (rail.height() - thumb.height()).max(1.0);
                        self.lane_scroll = (f.clamp(0.0, 1.0) * max as f32).round() as usize;
                    }
                }
                (Some(Drag::Bar(i, part, grab, dy, _)), Some(p)) if down => {
                    let (i, part, grab, dy) = (*i, *part, *grab, *dy);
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
                    if part == 0 {
                        // d'une ligne à l'autre : là où est le milieu de la barre qui suit la souris ; tirée
                        // au-delà du haut ou du bas, les lignes défilent
                        let top = p.y - dy;
                        let (n_lanes, scroll) = self.lane_view();
                        let mid = top + (LANE_H - 2.0) / 2.0;
                        let now = ui.input(|i| i.time);
                        if n_lanes > LANES_SHOWN && now - self.lane_tick > 0.15 {
                            if mid < lanes.top() && scroll > 0 {
                                self.lane_scroll = scroll - 1;
                                self.lane_tick = now;
                            } else if mid > lanes.bottom() && scroll + LANES_SHOWN < n_lanes {
                                self.lane_scroll = scroll + 1;
                                self.lane_tick = now;
                            }
                            ctx.request_repaint_after(std::time::Duration::from_millis(60));
                        }
                        let f = (mid - lanes.top()) / LANE_H + self.lane_view().1 as f32;
                        self.bar_drop = Some((i, self.edit.drop_at(i, f, nf, nt), top));
                    }
                }
                _ => {}
            }
            if !down {
                // poignée ou barre relâchée : une seule étape à annuler pour tout le glisser
                match self.drag.take() {
                    Some(Drag::Edge(_, _, before, _)) if before != self.edit => self.hist.commit(&before, "trim"),
                    Some(Drag::Bar(i, part, _, _, before)) => {
                        // sa ligne : là où on l'a lâchée, ou la sienne si elle y tient encore (sinon une
                        // nouvelle à sa place)
                        match self.bar_drop.take() {
                            Some((_, d, _)) if part == 0 => self.edit.place_note(i, d),
                            _ => self.edit.keep_lane(i),
                        }
                        self.show_lane(i);
                        if before != self.edit {
                            self.hist.commit(&before, "range");
                        }
                    }
                    // tête de lecture lâchée pendant une lecture : elle reprend de là
                    Some(Drag::Seek) if std::mem::take(&mut self.resume) => self.toggle_play(),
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
        // vidéo : les miniatures décodées depuis la dernière image de l'interface
        let mut want = Vec::new();
        let arrived: Vec<(usize, image::RgbaImage)> = match self.live.as_mut() {
            Some(live) => std::iter::from_fn(|| live.thumbs.take()).take(8).collect(),
            None => Vec::new(),
        };
        for (k, img) in arrived {
            self.add_thumb(&ctx, k, img, an.w as u32, (th * 2.0) as u32);
        }
        let mut j = (v0 / tile).floor();
        while x_of(j * tile) < track.right() {
            let x = x_of(j * tile);
            let mid = ((j + 0.5) * tile).clamp(0.0, total - 1.0) as u32;
            if j * tile < total {
                // une vidéo : une image clé à moins d'une demi-miniature fait l'affaire
                match self.thumb(&ctx, an, frame_of(an, mid), (tile / 2.0) as u32, (th * 2.0) as u32, &mut budget, &mut want) {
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
        if let Some(live) = self.live.as_mut() {
            if !want.is_empty() {
                ctx.request_repaint_after(Duration::from_millis(40)); // on regarde si elles sont arrivées
            }
            live.thumbs.want(want);
        } else if missing && !self.video {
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
        self.draw_bars(ui, &p, lanes, &self.bar_rects(lanes, &x_of), &x_of);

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
    fn zoom_view(&mut self, an: &Media, z: f32, at: f32, frac: f32) {
        let total = an.total.max(1) as f32;
        // au plus près : 8 images à l'écran
        let min_len = (an.delay.iter().copied().min().unwrap_or(100) as f32 * 8.0).min(total);
        let nl = (self.view.1 / z).clamp(min_len, total);
        self.view = ((at - frac * nl).clamp(0.0, total - nl), nl);
    }
}

/// L'image de la source affichée au temps `t` (ms).
fn frame_of(an: &Media, t: u32) -> usize {
    an.start.partition_point(|&s| s <= t).saturating_sub(1)
}

/// Le bord d'image (début d'une image, ou fin du GIF) le plus proche du temps `t`.
fn boundary(an: &Media, t: f32) -> u32 {
    let k = an.start.partition_point(|&s| s as f32 <= t);
    let before = an.start[k.saturating_sub(1)];
    let after = an.start.get(k).copied().unwrap_or(an.total);
    if t - before as f32 <= after as f32 - t {
        before
    } else {
        after
    }
}


/// Où l'original remplacé est gardé de côté tant que l'éditeur est ouvert : à côté, caché (le point :
/// ni la galerie ni la reprise des enregistrements ne le prennent), avec le numéro du programme.
fn kept_path(path: &Path) -> PathBuf {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    path.with_file_name(format!("{KEPT}{}-{name}", std::process::id()))
}

const KEPT: &str = ".shirokap~orig-";

/// Copies d'originaux laissées par un éditeur qui n'a pas pu les effacer (programme fermé d'un coup, PC
/// éteint) : effacées. Pas celles de ce programme (un éditeur ouvert les lit).
fn clean_kept(dir: &Path) {
    let mine = format!("{KEPT}{}-", std::process::id());
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if n.starts_with(KEPT) && !n.starts_with(&mine) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

impl Drop for MediaEdit {
    /// L'original remplacé gardé de côté n'est plus utile : effacé dès que ses lecteurs l'ont lâché.
    fn drop(&mut self) {
        if self.src == self.path {
            return;
        }
        self.live = None;
        let kept = self.src.clone();
        std::thread::spawn(move || {
            for _ in 0..100 {
                if std::fs::remove_file(&kept).is_ok() || !kept.exists() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            log(&format!("media editor: could not remove {}", kept.display()));
        });
    }
}


//! Montage d'un GIF ou d'une vidéo, indépendant de son format : les morceaux
//! gardés de la source (ce qui est entre eux est enlevé), mis bout à bout dans la sortie, une vitesse,
//! un recadrage et une taille de sortie, des annotations, avec l'historique pour annuler et rétablir. Les temps sont en
//! millisecondes de la source ; la vitesse ne change que la durée de la sortie.
use std::time::{Duration, Instant};

#[derive(Clone, PartialEq, Debug)]
pub struct Edit {
    /// morceaux gardés, dans l'ordre et sans chevauchement : [début, fin) dans la source, sur des bords
    /// d'images ; entre deux morceaux, un passage enlevé
    pub pieces: Vec<(u32, u32)>,
    /// ×0,25 à ×4
    pub speed: f32,
    /// zone gardée de l'image : x, y, largeur, hauteur (pixels de la source)
    pub crop: Option<[u32; 4]>,
    /// taille de sortie par rapport à l'image recadrée (1 = identique)
    pub scale: f32,
    /// annotations (texte, flèches, flou…) ; chacune sur sa ligne sous la frise, celles du haut
    /// dessinées devant
    pub notes: Vec<Note>,
    /// le son du fichier (vidéos)
    pub sound: Sound,
}

/// Pistes audio réglables, et volume maximal de chacune.
pub const TRACKS: usize = 8;
pub const VOL_MAX: f32 = 2.0;

/// Le son du fichier enregistré : pour chaque piste de la source (dans l'ordre du fichier), gardée ou
/// coupée, et son volume (1 : tel quel).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sound(pub [(bool, f32); TRACKS]);

impl Default for Sound {
    fn default() -> Sound {
        Sound([(true, 1.0); TRACKS])
    }
}

/// Une piste audio du résultat : une piste de la source telle quelle, ou un mélange de pistes à leur
/// volume (aucune : le silence).
#[derive(Clone, PartialEq, Debug)]
pub enum TrackOut {
    Same(usize),
    Mix(Vec<(usize, f32)>),
}

impl Sound {
    /// Volume de la piste `k` dans le fichier (0 : coupée).
    pub fn gain(&self, k: usize) -> f32 {
        self.0.get(k).map_or(1.0, |&(on, v)| if on { v.clamp(0.0, VOL_MAX) } else { 0.0 })
    }

    /// Les pistes qu'on règle dans un fichier de `n` pistes : toutes, sauf avec les pistes séparées (3 : le
    /// mélange, le son du PC, le micro), où le mélange est refait à partir des deux autres.
    pub fn rows(n: usize) -> std::ops::Range<usize> {
        if n == 3 {
            1..3
        } else {
            0..n.min(TRACKS)
        }
    }

    /// Rien n'est changé dans un fichier de `n` pistes.
    pub fn plain(&self, n: usize) -> bool {
        Sound::rows(n).all(|k| self.gain(k) == 1.0)
    }

    /// Les pistes du résultat, pour un fichier dont `cut` dit quelles pistes ne sont déjà que du silence
    /// (coupées par un export d'avant). `speed` : la vitesse change. None : le son n'est pas réglé, et rien
    /// ne demande de le refaire piste par piste.
    pub fn outputs(&self, cut: &[bool], speed: bool) -> Option<Vec<TrackOut>> {
        let n = cut.len();
        if n == 0 || self.plain(n) {
            // à une autre vitesse, tout est réencodé : une piste déjà coupée reste du vrai silence
            let again = speed && cut.contains(&true);
            return again.then(|| (0..n).map(|k| if cut[k] { TrackOut::Mix(Vec::new()) } else { TrackOut::Same(k) }).collect());
        }
        let mix = |from: std::ops::Range<usize>| {
            let v: Vec<(usize, f32)> = from.map(|k| (k, if cut[k] { 0.0 } else { self.gain(k) })).filter(|x| x.1 > 0.0).collect();
            match v.as_slice() {
                // une seule piste, telle quelle : rien à refaire
                [(k, g)] if *g == 1.0 => TrackOut::Same(*k),
                _ => TrackOut::Mix(v),
            }
        };
        Some((0..n).map(|k| if n == 3 && k == 0 { mix(1..3) } else { mix(k..k + 1) }).collect())
    }
}

/// Une annotation : ce qu'on dessine, en pixels de la source (avant recadrage et redimensionnement),
/// le passage où on la voit : [début, fin) en ms de la source, et la ligne de sa barre sous la frise.
#[derive(Clone, PartialEq, Debug)]
pub struct Note {
    pub op: crate::annot::Op,
    pub from: u32,
    pub to: u32,
    /// 0 : la ligne du haut, dessinée devant les autres (comme des calques). Deux annotations d'une même
    /// ligne ne se chevauchent pas dans le temps ; les lignes ne bougent que si on les déplace.
    pub lane: u32,
    /// apparaît et disparaît en fondu (vidéos)
    pub fade: bool,
}

/// Durée du fondu d'une annotation dans le fichier final (ms).
pub const FADE_MS: f32 = 250.0;

impl Note {
    /// Opacité (0 à 1) au temps `t` de la source : le fondu dure toujours `FADE_MS` dans le fichier, quelle
    /// que soit sa vitesse (`speed`), et au plus la moitié du passage. Un flou n'en a jamais : à moitié
    /// transparent, il laisserait voir ce qu'il cache.
    pub fn opacity(&self, t: u32, speed: f32) -> f32 {
        if !self.fade || matches!(self.op, crate::annot::Op::Blur { .. }) {
            return 1.0;
        }
        let len = self.to.saturating_sub(self.from) as f32;
        let d = (FADE_MS * speed).min(len / 2.0).max(1.0);
        let (since, left) = (t as f32 - self.from as f32, self.to as f32 - t as f32);
        (since.min(left) / d).clamp(0.0, 1.0)
    }
}

/// Où va la barre d'une annotation qu'on lâche : sur une ligne, ou sur une nouvelle ligne insérée à
/// cette place (celles d'en dessous descendent d'un cran).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum LaneDrop {
    On(u32),
    Insert(u32),
}

/// Une image de la sortie : quelle image de la source, quand elle commence (ms de montage, avant la
/// vitesse) et combien de temps elle reste.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OutFrame {
    pub src: usize,
    pub at: u32,
    pub dur: u32,
}

pub const SPEED_MIN: f32 = 0.25;
pub const SPEED_MAX: f32 = 4.0;

impl Edit {
    pub fn new(total: u32) -> Edit {
        Edit { pieces: vec![(0, total)], speed: 1.0, crop: None, scale: 1.0, notes: Vec::new(), sound: Sound::default() }
    }

    /// Durée du montage (ms de la source mis bout à bout, avant la vitesse).
    pub fn len(&self) -> u32 {
        self.pieces.iter().map(|(a, b)| b - a).sum()
    }

    /// Durée réelle de la sortie, vitesse comprise.
    pub fn out_ms(&self, edit_ms: u32) -> u32 {
        (edit_ms as f32 / self.speed).round() as u32
    }

    /// Le morceau qui contient le temps `t` de la source ; None dans un passage enlevé.
    pub fn piece_at(&self, t: u32) -> Option<usize> {
        self.pieces.iter().position(|&(a, b)| t >= a && t < b)
    }

    /// Temps du montage (avant la vitesse) d'un temps de la source ; dans un passage enlevé, celui où
    /// la sortie reprend.
    pub fn to_edit_time(&self, t: u32) -> u32 {
        let mut acc = 0;
        for &(a, b) in &self.pieces {
            if t < a {
                return acc;
            }
            if t < b {
                return acc + (t - a);
            }
            acc += b - a;
        }
        acc
    }

    /// Les passages enlevés : [début, fin) dans une source de `total` ms.
    pub fn gaps(&self, total: u32) -> Vec<(u32, u32)> {
        let mut out = Vec::new();
        let mut prev = 0;
        for &(a, b) in &self.pieces {
            if a > prev {
                out.push((prev, a));
            }
            prev = b;
        }
        if prev < total {
            out.push((prev, total));
        }
        out
    }

    /// Les images de la sortie. `start` et `delay` : début et durée de chaque image de la source (ms).
    pub fn frames(&self, start: &[u32], delay: &[u32]) -> Vec<OutFrame> {
        let mut out = Vec::new();
        let mut acc = 0;
        for &(a, b) in &self.pieces {
            // l'image qui est affichée au début du morceau (il commence sur un début d'image, en principe)
            let mut k = start.partition_point(|&s| s <= a).saturating_sub(1);
            while k < start.len() && start[k] < b {
                let s = start[k].max(a);
                let e = (start[k] + delay[k]).min(b);
                if e > s {
                    out.push(OutFrame { src: k, at: acc + (s - a), dur: e - s });
                }
                k += 1;
            }
            acc += b - a;
        }
        out
    }

    /// Coupe en deux, au temps `t` de la source, le morceau qui le contient. None si `t` est dans un
    /// passage enlevé ou déjà au début d'un morceau.
    pub fn split(&self, t: u32) -> Option<Edit> {
        let i = self.piece_at(t)?;
        let (a, b) = self.pieces[i];
        if t <= a {
            return None;
        }
        let mut e = self.clone();
        e.pieces[i] = (a, t);
        e.pieces.insert(i + 1, (t, b));
        Some(e)
    }

    /// Où peut aller un bord du morceau `i` (le gauche si `left`) : jusqu'au morceau voisin, ou au
    /// début / à la fin de la source (`total` ms), sans passer l'autre bord.
    pub fn edge_range(&self, i: usize, left: bool, total: u32) -> (u32, u32) {
        let (a, b) = self.pieces[i];
        if left {
            (if i == 0 { 0 } else { self.pieces[i - 1].1 }, b - 1)
        } else {
            (a + 1, self.pieces.get(i + 1).map(|p| p.0).unwrap_or(total))
        }
    }

    /// Le montage avec un bord du morceau `i` déplacé à `t` (déjà dans `edge_range`).
    pub fn with_edge(&self, i: usize, left: bool, t: u32) -> Edit {
        let mut e = self.clone();
        if left {
            e.pieces[i].0 = t;
        } else {
            e.pieces[i].1 = t;
        }
        e
    }

    /// Enlève un morceau : il devient un passage enlevé, et la sortie passe directement au suivant. Le
    /// dernier morceau ne peut pas être enlevé.
    pub fn delete(&self, i: usize) -> Option<Edit> {
        if self.pieces.len() <= 1 || i >= self.pieces.len() {
            return None;
        }
        let mut e = self.clone();
        e.pieces.remove(i);
        Some(e)
    }

    /// Taille de sortie (au moins 1 × 1) pour une source de `w` × `h`.
    pub fn out_size(&self, w: u32, h: u32) -> (u32, u32) {
        let [_, _, cw, ch] = self.crop.unwrap_or([0, 0, w, h]);
        (((cw as f32 * self.scale).round() as u32).max(1), ((ch as f32 * self.scale).round() as u32).max(1))
    }

    /// Le montage ne change rien à la source ?
    pub fn is_identity(&self, total: u32) -> bool {
        *self == Edit::new(total)
    }

    /// Les annotations visibles au temps `t` de la source, dans l'ordre où les dessiner : de la ligne
    /// du bas (derrière) à celle du haut (devant).
    pub fn notes_at(&self, t: u32) -> Vec<&Note> {
        let mut v: Vec<&Note> = self.notes.iter().filter(|n| n.from <= t && t < n.to).collect();
        v.sort_by_key(|n| std::cmp::Reverse(n.lane));
        v
    }

    /// Nombre de lignes de barres d'annotations.
    pub fn lane_count(&self) -> u32 {
        self.notes.iter().map(|n| n.lane + 1).max().unwrap_or(0)
    }

    /// Le passage [from, to) tient sur la ligne `lane` sans chevaucher une autre annotation (que
    /// `skip`) ?
    pub fn lane_fits(&self, lane: u32, from: u32, to: u32, skip: Option<usize>) -> bool {
        self.notes.iter().enumerate().all(|(i, n)| Some(i) == skip || n.lane != lane || n.to <= from || n.from >= to)
    }

    /// Ajoute une annotation devant les autres : sur la ligne du haut si elle y a la place, sinon sur
    /// une nouvelle ligne ajoutée en haut. Renvoie son numéro.
    pub fn add_note(&mut self, op: crate::annot::Op, from: u32, to: u32) -> usize {
        if !self.lane_fits(0, from, to, None) {
            for n in &mut self.notes {
                n.lane += 1;
            }
        }
        self.notes.push(Note { op, from, to, lane: 0, fade: false });
        self.notes.len() - 1
    }

    /// Où irait l'annotation `i`, avec le passage [from, to), lâchée à la hauteur `f` (en lignes depuis
    /// le haut : 1,5 = au milieu de la deuxième) : sur cette ligne si elle y tient ; sinon sur une
    /// nouvelle ligne juste au-dessus (moitié haute) ou juste en dessous (moitié basse). Sous la
    /// dernière ligne : une nouvelle ligne en bas.
    pub fn drop_at(&self, i: usize, f: f32, from: u32, to: u32) -> LaneDrop {
        let count = self.lane_count();
        let f = f.max(0.0);
        let l = f.floor() as u32;
        if l >= count {
            LaneDrop::Insert(count)
        } else if self.lane_fits(l, from, to, Some(i)) {
            LaneDrop::On(l)
        } else if f.fract() < 0.5 {
            LaneDrop::Insert(l)
        } else {
            LaneDrop::Insert(l + 1)
        }
    }

    /// Pose l'annotation `i` (son passage déjà changé) selon `d`, puis enlève les lignes restées vides.
    pub fn place_note(&mut self, i: usize, d: LaneDrop) {
        match d {
            LaneDrop::On(l) => self.notes[i].lane = l,
            LaneDrop::Insert(l) => {
                for (k, n) in self.notes.iter_mut().enumerate() {
                    if k != i && n.lane >= l {
                        n.lane += 1;
                    }
                }
                self.notes[i].lane = l;
            }
        }
        self.compact_lanes();
    }

    /// La ligne de l'annotation `i` après avoir changé son passage (en tirant un de ses bouts) : la
    /// sienne si elle y tient encore, sinon une nouvelle ligne à sa place (les autres descendent).
    pub fn keep_lane(&mut self, i: usize) {
        let n = &self.notes[i];
        let d = if self.lane_fits(n.lane, n.from, n.to, Some(i)) { LaneDrop::On(n.lane) } else { LaneDrop::Insert(n.lane) };
        self.place_note(i, d);
    }

    /// Enlève l'annotation `i` (sa ligne disparaît si elle y était seule).
    pub fn remove_note(&mut self, i: usize) {
        self.notes.remove(i);
        self.compact_lanes();
    }

    /// Enlève les lignes vides : celles d'en dessous remontent, sans changer d'ordre.
    pub fn compact_lanes(&mut self) {
        let mut used: Vec<u32> = self.notes.iter().map(|n| n.lane).collect();
        used.sort_unstable();
        used.dedup();
        for n in &mut self.notes {
            n.lane = used.partition_point(|&u| u < n.lane) as u32;
        }
    }
}

/// Annuler / rétablir : les états d'avant. Un réglage qu'on fait glisser (vitesse, taille, couleur ou
/// épaisseur d'une annotation) ne fait
/// qu'une étape tant que les changements se suivent de près.
#[derive(Default)]
pub struct History {
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    last: Option<(&'static str, Instant)>,
}

impl History {
    /// À appeler avec l'état d'AVANT un changement.
    pub fn commit(&mut self, before: &Edit, kind: &'static str) {
        // seuls les réglages qu'on fait glisser se regroupent ; deux coupes restent deux étapes
        let slider = matches!(kind, "speed" | "scale" | "style");
        let merge = slider && self.last.is_some_and(|(k, t)| k == kind && t.elapsed() < Duration::from_millis(800)) && !self.undo.is_empty();
        if !merge {
            self.undo.push(before.clone());
            if self.undo.len() > 200 {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.last = Some((kind, Instant::now()));
    }

    pub fn undo(&mut self, cur: &mut Edit) -> bool {
        let Some(e) = self.undo.pop() else { return false };
        self.redo.push(std::mem::replace(cur, e));
        self.last = None;
        true
    }

    pub fn redo(&mut self, cur: &mut Edit) -> bool {
        let Some(e) = self.redo.pop() else { return false };
        self.undo.push(std::mem::replace(cur, e));
        self.last = None;
        true
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(n: u32) -> crate::annot::Op {
        crate::annot::Op::Step { pos: eframe::egui::pos2(0.0, 0.0), n, col: [0, 0, 0], size: 1.0 }
    }

    fn lanes(e: &Edit) -> Vec<u32> {
        e.notes.iter().map(|n| n.lane).collect()
    }

    #[test]
    fn sound_of_the_file() {
        use TrackOut::{Mix, Same};
        let set = |v: &[(usize, bool, f32)]| {
            let mut s = Sound::default();
            v.iter().for_each(|&(k, on, g)| s.0[k] = (on, g));
            s
        };
        assert_eq!(set(&[]).outputs(&[false; 3], false), None);
        // micro coupé : le mélange devient le son du PC, rien n'est réencodé
        assert_eq!(set(&[(2, false, 1.0)]).outputs(&[false; 3], false), Some(vec![Same(1), Same(1), Mix(vec![])]));
        // micro plus fort : le mélange refait, le son du PC tel quel
        assert_eq!(set(&[(2, true, 1.5)]).outputs(&[false; 3], false), Some(vec![Mix(vec![(1, 1.0), (2, 1.5)]), Same(1), Mix(vec![(2, 1.5)])]));
        assert_eq!(set(&[(1, false, 1.0), (2, false, 1.0)]).outputs(&[false; 3], false), Some(vec![Mix(vec![]); 3]));
        // le mélange lui-même ne se règle pas ; une seule piste, oui
        assert_eq!(set(&[(0, true, 0.5)]).outputs(&[false; 3], false), None);
        assert_eq!(set(&[(0, true, 0.5)]).outputs(&[false; 1], false), Some(vec![Mix(vec![(0, 0.5)])]));
        assert_eq!(set(&[(0, true, 0.5)]).outputs(&[false; 2], false), Some(vec![Mix(vec![(0, 0.5)]), Same(1)]));
        assert_eq!(set(&[(0, false, 1.0)]).outputs(&[false; 0], false), None);
        // déjà coupée : pas reprise dans le mélange, et du vrai silence même à une autre vitesse
        let cut = [false, false, true];
        assert_eq!(set(&[(1, true, 0.5), (2, true, 2.0)]).outputs(&cut, false), Some(vec![Mix(vec![(1, 0.5)]), Mix(vec![(1, 0.5)]), Mix(vec![])]));
        assert_eq!(set(&[]).outputs(&cut, false), None);
        assert_eq!(set(&[]).outputs(&cut, true), Some(vec![Same(0), Same(1), Mix(vec![])]));
        assert_eq!(set(&[]).outputs(&[false; 3], true), None);
    }

    #[test]
    fn new_notes_go_in_front() {
        let mut e = Edit::new(10_000);
        e.add_note(step(1), 0, 10_000);
        e.add_note(step(2), 0, 10_000);
        e.add_note(step(3), 0, 10_000);
        // la plus récente en haut, donc devant ; aucune ligne cachée
        assert_eq!(lanes(&e), [2, 1, 0]);
        assert_eq!(e.lane_count(), 3);
        let order: Vec<_> = e.notes_at(500).iter().map(|n| n.op.clone()).collect();
        assert_eq!(order, [step(1), step(2), step(3)]);
        // une courte qui a la place sur la ligne du haut y va
        let mut e = Edit::new(10_000);
        e.add_note(step(1), 0, 2_000);
        e.add_note(step(2), 5_000, 8_000);
        assert_eq!(lanes(&e), [0, 0]);
    }

    #[test]
    fn dropping_a_bar() {
        let mut e = Edit::new(10_000);
        e.add_note(step(1), 0, 4_000); // 2
        e.add_note(step(2), 0, 4_000); // 1
        e.add_note(step(3), 0, 4_000); // 0
        assert_eq!(lanes(&e), [2, 1, 0]);
        // la 3 (ligne 0) passe après la 1 (ligne 2) dans le temps : elle y tient
        e.notes[2].from = 5_000;
        e.notes[2].to = 9_000;
        assert_eq!(e.drop_at(2, 2.4, 5_000, 9_000), LaneDrop::On(2));
        e.place_note(2, LaneDrop::On(2));
        // la ligne du haut, vide, disparaît : les autres remontent sans changer d'ordre
        assert_eq!(lanes(&e), [1, 0, 1]);
        // lâchée sur une ligne où elle chevauche : une nouvelle ligne au-dessus (moitié haute)…
        let mut f = e.clone();
        assert_eq!(f.drop_at(1, 1.2, 0, 4_000), LaneDrop::Insert(1));
        f.place_note(1, LaneDrop::Insert(1));
        assert_eq!(lanes(&f), [1, 0, 1]); // seule sur sa ligne : rien ne change
        // …ou en dessous (moitié basse)
        let mut f = e.clone();
        f.notes[2].from = 1_000; // chevauche la 1 sur la ligne 1
        assert_eq!(f.drop_at(2, 1.7, 1_000, 9_000), LaneDrop::Insert(2));
        f.place_note(2, LaneDrop::Insert(2));
        assert_eq!(lanes(&f), [1, 0, 2]);
        // sous la dernière ligne : une nouvelle ligne en bas
        assert_eq!(e.drop_at(1, 5.0, 0, 4_000), LaneDrop::Insert(2));
        let mut f = e.clone();
        f.place_note(1, LaneDrop::Insert(2));
        assert_eq!(lanes(&f), [0, 1, 0]);
    }

    #[test]
    fn stretching_a_bar_over_another() {
        let mut e = Edit::new(10_000);
        e.add_note(step(1), 0, 3_000);
        e.add_note(step(2), 5_000, 9_000);
        e.add_note(step(3), 0, 10_000);
        assert_eq!(lanes(&e), [1, 1, 0]);
        // la 1 s'allonge jusque sous la 2 : elle garde sa place, une ligne s'insère, les autres descendent
        e.notes[0].to = 6_000;
        e.keep_lane(0);
        assert_eq!(lanes(&e), [1, 2, 0]);
        // enlever la 2 : sa ligne disparaît
        e.remove_note(1);
        assert_eq!(lanes(&e), [1, 0]);
    }
}

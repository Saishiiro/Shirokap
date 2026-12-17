//! Montage d'une animation, indépendant de son format (GIF aujourd'hui, vidéo ensuite) : les morceaux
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
    /// annotations (texte, flèches, flou…), dans l'ordre où elles se superposent
    pub notes: Vec<Note>,
}

/// Une annotation : ce qu'on dessine, en pixels de la source (avant recadrage et redimensionnement),
/// et le passage où on la voit : [début, fin) en ms de la source.
#[derive(Clone, PartialEq, Debug)]
pub struct Note {
    pub op: crate::annot::Op,
    pub from: u32,
    pub to: u32,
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
        Edit { pieces: vec![(0, total)], speed: 1.0, crop: None, scale: 1.0, notes: Vec::new() }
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

    /// Les annotations visibles au temps `t` de la source (dans l'ordre où elles se superposent).
    pub fn notes_at(&self, t: u32) -> impl Iterator<Item = &Note> {
        self.notes.iter().filter(move |n| n.from <= t && t < n.to)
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

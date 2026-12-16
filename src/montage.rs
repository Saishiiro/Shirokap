//! Montage d'une animation, indépendant de son format (GIF aujourd'hui, vidéo ensuite) : les morceaux
//! gardés de la source, mis bout à bout, une vitesse, un recadrage et une taille de sortie, avec
//! l'historique pour annuler et rétablir. Les temps sont en millisecondes de la source ; la vitesse ne
//! change que la durée de la sortie.
use std::time::{Duration, Instant};

#[derive(Clone, PartialEq, Debug)]
pub struct Edit {
    /// morceaux gardés, dans l'ordre : [début, fin) dans la source, sur des débuts d'images
    pub pieces: Vec<(u32, u32)>,
    /// ×0,25 à ×4
    pub speed: f32,
    /// zone gardée de l'image : x, y, largeur, hauteur (pixels de la source)
    pub crop: Option<[u32; 4]>,
    /// taille de sortie par rapport à l'image recadrée (1 = identique)
    pub scale: f32,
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
        Edit { pieces: vec![(0, total)], speed: 1.0, crop: None, scale: 1.0 }
    }

    /// Durée du montage (ms de la source mis bout à bout, avant la vitesse).
    pub fn len(&self) -> u32 {
        self.pieces.iter().map(|(a, b)| b - a).sum()
    }

    /// Durée réelle de la sortie, vitesse comprise.
    pub fn out_ms(&self, edit_ms: u32) -> u32 {
        (edit_ms as f32 / self.speed).round() as u32
    }

    /// Place de chaque morceau dans le montage : [début, fin) en ms de montage.
    pub fn spans(&self) -> Vec<(u32, u32)> {
        let mut t = 0;
        self.pieces
            .iter()
            .map(|(a, b)| {
                let s = (t, t + (b - a));
                t += b - a;
                s
            })
            .collect()
    }

    /// Le morceau qui contient le temps `t` du montage.
    pub fn piece_at(&self, t: u32) -> usize {
        let spans = self.spans();
        spans.iter().position(|&(s, e)| t >= s && t < e).unwrap_or(spans.len().saturating_sub(1))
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

    /// Coupe le morceau qui contient `t` (ms de montage) en deux à cet endroit. None si `t` est déjà
    /// le bord d'un morceau.
    pub fn split(&self, t: u32) -> Option<Edit> {
        let i = self.piece_at(t);
        let (s, _) = self.spans()[i];
        let (a, b) = self.pieces[i];
        let cut = a + (t - s);
        if cut <= a || cut >= b {
            return None;
        }
        let mut e = self.clone();
        e.pieces[i] = (a, cut);
        e.pieces.insert(i + 1, (cut, b));
        Some(e)
    }

    /// Enlève un morceau ; le reste se recolle. Le dernier morceau ne peut pas être enlevé.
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
}

/// Annuler / rétablir : les états d'avant. Un réglage qu'on fait glisser (vitesse, taille) ne fait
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
        let slider = matches!(kind, "speed" | "scale");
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

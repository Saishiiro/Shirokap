//! Changer la vitesse d'un son sans changer sa hauteur (pas de voix plus aiguë en accéléré, ni plus
//! grave au ralenti) : méthode WSOLA. Le son est découpé en morceaux d'environ 30 ms qui se
//! chevauchent à moitié ; on les reprend plus ou moins espacés selon la vitesse, et chaque morceau est
//! choisi, à quelques millisecondes près, là où il prolonge le mieux le précédent (pas de cassure
//! audible). Fonctionne au fil de l'eau : on donne le son décodé, on reprend le son à la nouvelle vitesse.

use std::f32::consts::PI;

pub struct Stretch {
    ch: usize,
    speed: f64,
    /// longueur d'un morceau, demi-longueur (le pas en sortie), rayon de la recherche (en images audio)
    n: usize,
    hs: usize,
    delta: usize,
    win: Vec<f32>,
    /// son reçu (entrelacé) : `input[0]` est l'image audio numéro `base` depuis le début
    input: Vec<f32>,
    base: usize,
    /// où prendre le prochain morceau (avant l'ajustement), et le début du morceau d'avant
    pos: f64,
    prev: Option<usize>,
    /// morceaux superposés pas encore sortis
    ola: Vec<f32>,
}

impl Stretch {
    /// `rate` : images audio par seconde ; `speed` : 2 = deux fois plus vite.
    pub fn new(ch: usize, rate: u32, speed: f64) -> Stretch {
        let ch = ch.max(1);
        let n = ((rate as f64 * 0.03) as usize / 2 * 2).max(64);
        let hs = n / 2;
        // fenêtre de Hann « périodique » : deux fenêtres décalées d'une demi-longueur font 1 partout
        let win = (0..n).map(|j| 0.5 - 0.5 * (2.0 * PI * j as f32 / n as f32).cos()).collect();
        Stretch { ch, speed: speed.clamp(0.1, 10.0), n, hs, delta: (rate as usize / 100).max(8), win, input: Vec::new(), base: 0, pos: 0.0, prev: None, ola: vec![0.0; n * ch] }
    }

    pub fn speed(&self) -> f64 {
        self.speed
    }

    /// Repart de zéro (après un déplacement dans le son) à cette vitesse.
    pub fn reset(&mut self, speed: f64) {
        self.speed = speed.clamp(0.1, 10.0);
        self.input.clear();
        self.base = 0;
        self.pos = 0.0;
        self.prev = None;
        self.ola.iter_mut().for_each(|x| *x = 0.0);
    }

    /// Ajoute du son reçu (entrelacé).
    pub fn push(&mut self, s: &[f32]) {
        self.input.extend_from_slice(s);
    }

    /// Le son reçu, sans le moindre changement (vitesse 1) : rien n'est retouché.
    fn passthrough(&self) -> bool {
        (self.speed - 1.0).abs() < 1e-6
    }

    /// Rend tout le son qu'on peut déjà sortir (ajouté à `out`).
    pub fn pull(&mut self, out: &mut Vec<f32>) {
        if self.passthrough() {
            out.append(&mut self.input);
            return;
        }
        let (ch, n, hs, delta) = (self.ch, self.n, self.hs, self.delta);
        loop {
            let have = self.base + self.input.len() / ch;
            let nominal = (self.pos.round() as usize).max(self.base);
            // il faut de quoi chercher autour de la position prévue, et la suite naturelle du morceau d'avant
            let mut need = nominal + delta + n;
            if let Some(p) = self.prev {
                need = need.max(p + hs + n);
            }
            if have < need {
                break;
            }
            let k = match self.prev {
                Some(p) => self.best(nominal, p + hs),
                None => nominal,
            };
            // morceau fenêtré, superposé à la fin du précédent
            let at = (k - self.base) * ch;
            for j in 0..n {
                let w = self.win[j];
                for c in 0..ch {
                    self.ola[j * ch + c] += w * self.input[at + j * ch + c];
                }
            }
            out.extend_from_slice(&self.ola[..hs * ch]);
            self.ola.copy_within(hs * ch.., 0);
            let len = self.ola.len();
            self.ola[len - hs * ch..].iter_mut().for_each(|x| *x = 0.0);
            self.prev = Some(k);
            self.pos += hs as f64 * self.speed;
            // ce qui ne servira plus (avant le prochain morceau possible) est oublié
            let keep = (self.pos.round() as usize).saturating_sub(delta).min(k + hs).max(self.base);
            let drop = keep - self.base;
            if drop > 0 {
                self.input.drain(..drop * ch);
                self.base = keep;
            }
        }
    }

    /// Le début de morceau, à `delta` près autour de `nominal`, qui ressemble le plus à `natural` (la
    /// suite du morceau d'avant) sur la partie où ils se superposent : corrélation normalisée, sur le
    /// son ramené en mono, un point sur deux.
    fn best(&self, nominal: usize, natural: usize) -> usize {
        let (ch, hs) = (self.ch, self.hs);
        let mono = |i: usize| -> f32 {
            let at = (i - self.base) * ch;
            self.input[at..at + ch].iter().sum::<f32>()
        };
        let reference: Vec<f32> = (0..hs).step_by(2).map(|j| mono(natural + j)).collect();
        let lo = nominal.saturating_sub(self.delta).max(self.base);
        let hi = nominal + self.delta;
        let score = |k: usize| -> f32 {
            let (mut dot, mut energy) = (0.0f32, 1e-9f32);
            for (i, r) in reference.iter().enumerate() {
                let x = mono(k + 2 * i);
                dot += x * r;
                energy += x * x;
            }
            dot / energy.sqrt()
        };
        // grossièrement (un pas sur quatre), puis autour du meilleur
        let mut best = (nominal.clamp(lo, hi), f32::MIN);
        for k in (lo..=hi).step_by(4) {
            let s = score(k);
            if s > best.1 {
                best = (k, s);
            }
        }
        let (c, _) = best;
        for k in c.saturating_sub(3).max(lo)..=(c + 3).min(hi) {
            let s = score(k);
            if s > best.1 {
                best = (k, s);
            }
        }
        best.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fréquence dominante d'un son mono (comptage des passages par zéro, assez précis pour un son pur).
    fn freq(x: &[f32], rate: f64) -> f64 {
        let crossings = x.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        crossings as f64 * rate / x.len() as f64
    }

    fn run(input: &[f32], ch: usize, speed: f64, chunk: usize) -> Vec<f32> {
        let mut s = Stretch::new(ch, 48000, speed);
        let mut out = Vec::new();
        for c in input.chunks(chunk * ch) {
            s.push(c);
            s.pull(&mut out);
        }
        out
    }

    #[test]
    fn keeps_the_pitch_and_scales_the_length() {
        let rate = 48000.0;
        let secs = 4.0;
        // stéréo : 440 Hz à gauche, 660 Hz à droite
        let n = (rate * secs) as usize;
        let mut input = Vec::with_capacity(n * 2);
        for i in 0..n {
            let t = i as f64 / rate;
            input.push((2.0 * std::f64::consts::PI * 440.0 * t).sin() as f32 * 0.5);
            input.push((2.0 * std::f64::consts::PI * 660.0 * t).sin() as f32 * 0.5);
        }
        for speed in [0.5, 0.75, 1.5, 2.0, 4.0] {
            let out = run(&input, 2, speed, 1000);
            let frames = out.len() / 2;
            let expect = n as f64 / speed;
            assert!((frames as f64 - expect).abs() < 0.03 * expect + 3000.0, "speed {speed}: {frames} frames, expected {expect}");
            // hauteur gardée sur chaque côté (hors du tout début et de la fin)
            let mid = &out[out.len() / 4..out.len() * 3 / 4];
            let left: Vec<f32> = mid.iter().step_by(2).copied().collect();
            let right: Vec<f32> = mid.iter().skip(1).step_by(2).copied().collect();
            let (fl, fr) = (freq(&left, rate), freq(&right, rate));
            assert!((fl - 440.0).abs() < 4.0, "speed {speed}: left {fl} Hz");
            assert!((fr - 660.0).abs() < 6.0, "speed {speed}: right {fr} Hz");
            // volume régulier : pas de trous ni de bosses aux raccords
            let rms: Vec<f32> = left.chunks(480).map(|c| (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt()).collect();
            let (lo, hi) = rms.iter().fold((f32::MAX, f32::MIN), |(a, b), &r| (a.min(r), b.max(r)));
            assert!(lo > 0.30 && hi < 0.40, "speed {speed}: level from {lo} to {hi}");
        }
    }

    #[test]
    fn same_result_whatever_the_chunks() {
        let input: Vec<f32> = (0..96000).map(|i| ((i as f32 * 0.031).sin() + (i as f32 * 0.0071).sin()) * 0.3).collect();
        let a = run(&input, 1, 1.7, 997);
        let b = run(&input, 1, 1.7, 64);
        let m = a.len().min(b.len());
        assert!(m > 40000);
        assert!(a[..m].iter().zip(&b[..m]).all(|(x, y)| (x - y).abs() < 1e-6));
    }

    #[test]
    fn speed_one_changes_nothing() {
        let input: Vec<f32> = (0..10000).map(|i| (i as f32 * 0.01).sin()).collect();
        assert_eq!(run(&input, 1, 1.0, 333), input);
    }
}

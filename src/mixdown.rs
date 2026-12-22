//! Le son d'une vidéo exportée, refait à partir de ses pistes : chacune à son volume, additionnées, avec
//! une protection contre la saturation (les volumes montent à 200 %). Rien ici ne dépend de Windows.
use std::collections::VecDeque;

/// Additionne des pistes au même rythme (échantillons entrelacés, `ch` canaux), chacune à sa place dans le
/// temps. Ce qui sort est ce que toutes les pistes ont déjà donné.
pub struct Mixer {
    ch: usize,
    rate: f64,
    /// place (en images audio) du premier échantillon en attente
    base: u64,
    acc: VecDeque<f32>,
    /// jusqu'où chaque piste a donné son son
    fill: Vec<u64>,
}

impl Mixer {
    pub fn new(ch: usize, rate: f64, sources: usize) -> Mixer {
        Mixer { ch: ch.max(1), rate, base: 0, acc: VecDeque::new(), fill: vec![0; sources] }
    }

    /// Le son `pcm` de la piste `k`, qui commence à `at` (secondes), au volume `gain`. Un trou reste
    /// silencieux ; ce qui a déjà été donné est sauté.
    pub fn add(&mut self, k: usize, at: f64, pcm: &[f32], gain: f32) {
        let ch = self.ch;
        let Some(&fill) = self.fill.get(k) else { return };
        let mut from = (at * self.rate).round().max(0.0) as u64;
        // les morceaux se suivent : un arrondi de l'horodatage ne fait ni trou ni répétition (un clic)
        if from.abs_diff(fill) as f64 <= self.rate * 0.002 {
            from = fill;
        }
        let skip = (fill.max(self.base).saturating_sub(from) as usize).min(pcm.len() / ch);
        let pcm = &pcm[skip * ch..pcm.len() / ch * ch];
        let from = from + skip as u64;
        let end = from + (pcm.len() / ch) as u64;
        if pcm.is_empty() {
            return;
        }
        let need = (end - self.base) as usize * ch;
        if self.acc.len() < need {
            self.acc.resize(need, 0.0);
        }
        let at = (from - self.base) as usize * ch;
        for (a, s) in self.acc.range_mut(at..need).zip(pcm) {
            *a += s * gain;
        }
        self.fill[k] = end;
    }

    /// La piste `k` n'a plus rien à donner.
    pub fn done(&mut self, k: usize) {
        if let Some(f) = self.fill.get_mut(k) {
            *f = u64::MAX;
        }
    }

    /// Le son prêt.
    pub fn take(&mut self) -> Vec<f32> {
        let upto = self.fill.iter().copied().min().unwrap_or(u64::MAX);
        let n = (upto.saturating_sub(self.base).min((self.acc.len() / self.ch) as u64)) as usize;
        self.base += n as u64;
        self.acc.drain(..n * self.ch).collect()
    }
}

/// Le plus fort que le son puisse sortir (un peu sous le maximum : l'AAC dépasse légèrement ce qu'on lui
/// donne).
const TOP: f32 = 0.96;

/// Protection contre la saturation : le volume baisse juste avant un passage trop fort (il est vu
/// quelques millisecondes d'avance) et remonte doucement après. Sous `TOP`, le son n'est pas touché.
pub struct Limiter {
    ch: usize,
    /// l'avance (images audio)
    n: usize,
    /// son en attente, et le volume qu'il faudrait à chaque image audio
    wait: VecDeque<f32>,
    /// minimum glissant de ces volumes sur `n` images : (place, volume), croissants
    low: VecDeque<(u64, f32)>,
    seen: u64,
    /// volume suivi : descend d'un coup, remonte doucement ; puis sa moyenne sur `n` images
    r: f32,
    back: f32,
    last: VecDeque<f32>,
    sum: f64,
}

impl Limiter {
    pub fn new(ch: usize, rate: f64) -> Limiter {
        let n = ((rate * 0.005) as usize).max(8);
        // remonte des deux tiers en 120 ms
        let back = 1.0 - (-1.0 / (rate * 0.12)).exp();
        Limiter { ch: ch.max(1), n, wait: VecDeque::new(), low: VecDeque::new(), seen: 0, r: 1.0, back: back as f32, last: std::iter::repeat_n(1.0, n).collect(), sum: n as f64 }
    }

    /// Prend `pcm` et ajoute à `out` ce qui peut sortir (tout sauf les `n` dernières images audio).
    pub fn push(&mut self, pcm: &[f32], out: &mut Vec<f32>) {
        for f in pcm.chunks_exact(self.ch) {
            let peak = f.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            self.step(if peak > TOP { TOP / peak } else { 1.0 }, Some(f), out);
        }
    }

    /// Fait sortir la fin.
    pub fn finish(&mut self, out: &mut Vec<f32>) {
        while !self.wait.is_empty() {
            self.step(1.0, None, out);
        }
    }

    fn step(&mut self, need: f32, f: Option<&[f32]>, out: &mut Vec<f32>) {
        while self.low.back().is_some_and(|l| l.1 >= need) {
            self.low.pop_back();
        }
        self.low.push_back((self.seen, need));
        while self.low.front().is_some_and(|l| l.0 + (self.n as u64) <= self.seen) {
            self.low.pop_front();
        }
        self.seen += 1;
        self.wait.extend(f.unwrap_or(&[]));
        // les premières images : on prend d'abord l'avance
        if self.seen < self.n as u64 && f.is_some() {
            return;
        }
        let m = self.low.front().map_or(1.0, |l| l.1);
        self.r = if m < self.r { m } else { self.r + (m - self.r) * self.back };
        self.sum += self.r as f64 - self.last.pop_front().unwrap_or(1.0) as f64;
        self.last.push_back(self.r);
        let g = ((self.sum / self.n as f64) as f32).min(1.0);
        let k = self.ch.min(self.wait.len());
        // (rien à changer : les échantillons sortent tels quels)
        out.extend(self.wait.drain(..k).map(|s| if g > 0.99999 { s } else { (s * g).clamp(-1.0, 1.0) }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(n: usize, f: f64, a: f32) -> Vec<f32> {
        (0..n).flat_map(|i| [((i as f64 * f * std::f64::consts::TAU / 48000.0).sin() as f32) * a; 2]).collect()
    }

    #[test]
    fn tracks_add_up_in_step() {
        let mut m = Mixer::new(1, 1000.0, 2);
        // des morceaux de tailles différentes, l'horodatage arrondi, un trou dans la deuxième piste
        m.add(0, 0.0, &[0.1; 10], 1.0);
        assert!(m.take().is_empty());
        m.add(1, 0.0, &[0.2; 4], 0.5);
        assert_eq!(m.take().len(), 4);
        m.add(0, 0.0101, &[0.1; 10], 1.0);
        m.add(1, 0.012, &[0.2; 8], 0.5);
        let v = m.take();
        assert_eq!(v.len(), 16);
        assert!(v[..8].iter().all(|x| (x - 0.1).abs() < 1e-6) && v[8..].iter().all(|x| (x - 0.2).abs() < 1e-6), "{v:?}");
        // relu après un saut : pas donné deux fois
        m.add(0, 0.015, &[0.1; 10], 1.0);
        m.done(1);
        assert_eq!(m.take().len(), 5);
        m.done(0);
        assert!(m.take().is_empty());
    }

    #[test]
    fn quiet_sound_is_untouched() {
        let x = sine(48000, 440.0, 0.9);
        let (mut l, mut out) = (Limiter::new(2, 48000.0), Vec::new());
        for c in x.chunks(701) {
            l.push(&c[..c.len() / 2 * 2], &mut out);
        }
        l.finish(&mut out);
        let whole: usize = x.chunks(701).map(|c| c.len() / 2 * 2).sum();
        assert_eq!(out.len(), whole);
        let (mut l, mut out) = (Limiter::new(2, 48000.0), Vec::new());
        l.push(&x, &mut out);
        l.finish(&mut out);
        assert_eq!(out, x);
    }

    #[test]
    fn loud_sound_never_clips() {
        // deux fois trop fort pendant un quart de seconde, au milieu d'un son calme
        let mut x = sine(48000, 220.0, 0.3);
        for (i, s) in x.iter_mut().enumerate() {
            if (40000..64000).contains(&i) {
                *s *= 6.0;
            }
        }
        let (mut l, mut out) = (Limiter::new(2, 48000.0), Vec::new());
        l.push(&x, &mut out);
        l.finish(&mut out);
        assert_eq!(out.len(), x.len());
        let peak = |v: &[f32]| v.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak(&out) <= TOP + 1e-3, "{}", peak(&out));
        // le passage fort reste fort, et le calme d'avant intact
        assert!(peak(&out[50000..60000]) > 0.9);
        assert_eq!(out[..38000], x[..38000]);
        // jamais de saut plus grand que ceux du son lui-même
        let jump = |v: &[f32]| v.windows(3).fold(0.0f32, |m, w| m.max((w[2] - w[0]).abs()));
        assert!(jump(&out) <= jump(&x) * 1.05);
    }
}

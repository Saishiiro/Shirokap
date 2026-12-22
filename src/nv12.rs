//! Recadrer et réduire une image NV12 (le format que les encodeurs vidéo reçoivent : la luminance en
//! pleine taille, puis les couleurs U et V entrelacées en demi-taille), pour l'export d'une vidéo
//! recadrée ou plus petite. La réduction fait la moyenne des pixels couverts (filtre en triangle élargi
//! au rapport de réduction) : pas de crénelage ni de scintillement, comme une réduction d'image soignée.
//! Le travail est réparti sur plusieurs cœurs (une image 1080p en 720p : quelques millisecondes).

/// Les poids d'un passage (une dimension) : pour chaque pixel de sortie, le premier pixel source pris et
/// ses `k` poids (en 1/16384, leur somme fait 16384 ; complétés par des zéros), rangés à la suite.
struct Taps {
    first: Vec<usize>,
    k: usize,
    weights: Vec<u32>,
}

const ONE: u32 = 1 << 14;

fn taps(src: usize, dst: usize) -> Taps {
    let ratio = src as f64 / dst as f64;
    // un pixel de sortie couvre `ratio` pixels de la source : le triangle va jusque-là de chaque côté
    let support = ratio.max(1.0);
    let mut rows: Vec<(usize, Vec<u32>)> = Vec::with_capacity(dst);
    for o in 0..dst {
        let center = (o as f64 + 0.5) * ratio - 0.5;
        let lo = ((center - support).floor() as isize + 1).max(0) as usize;
        let hi = ((center + support).ceil() as isize - 1).min(src as isize - 1).max(lo as isize) as usize;
        let mut w: Vec<f64> = (lo..=hi).map(|i| (1.0 - ((i as f64 - center).abs() / support)).max(0.0)).collect();
        if w.iter().sum::<f64>() <= 0.0 {
            w = vec![0.0; hi - lo + 1];
            let near = (center.round().max(0.0) as usize).clamp(lo, hi);
            w[near - lo] = 1.0;
        }
        let sum: f64 = w.iter().sum();
        // en entiers, la somme exactement à ONE (le reste sur le poids le plus fort)
        let mut q: Vec<i64> = w.iter().map(|x| (x / sum * ONE as f64).round() as i64).collect();
        let diff = ONE as i64 - q.iter().sum::<i64>();
        if let Some(m) = (0..q.len()).max_by_key(|&k| q[k]) {
            q[m] += diff;
        }
        rows.push((lo, q.into_iter().map(|x| x.max(0) as u32).collect()));
    }
    let k = rows.iter().map(|r| r.1.len()).max().unwrap_or(1);
    let mut first = Vec::with_capacity(dst);
    let mut weights = vec![0u32; dst * k];
    for (o, (lo, q)) in rows.into_iter().enumerate() {
        // près du bord droit : le premier pixel recule pour que les `k` pixels existent (poids nuls devant)
        let f = lo.min(src.saturating_sub(k));
        let shift = lo - f;
        weights[o * k + shift..o * k + shift + q.len()].copy_from_slice(&q);
        first.push(f);
    }
    Taps { first, k, weights }
}

/// Un plan (luminance : `ch` = 1, couleurs : `ch` = 2 entrelacées) : la zone `x, y, w, h` (en pixels du
/// plan) d'une image de lignes de `pitch` octets, réduite en `ow` × `oh`, écrite sans marge dans `out`.
fn plane(src: &[u8], pitch: usize, (x, y, w, h): (usize, usize, usize, usize), ch: usize, (ow, oh): (usize, usize), out: &mut [u8], threads: usize) {
    let row_out = ow * ch;
    // même taille : une simple recopie des lignes
    if (w, h) == (ow, oh) {
        for (r, line) in out.chunks_mut(row_out).take(oh).enumerate() {
            let at = (y + r) * pitch + x * ch;
            line.copy_from_slice(&src[at..at + row_out]);
        }
        return;
    }
    let (tx, ty) = (taps(w, ow), taps(h, oh));
    let row_in = w * ch;
    // 1. en hauteur d'abord (des lignes entières : rapide), vers des lignes de 16 bits (précision gardée)
    let mut mid = vec![0u16; oh * row_in];
    let band = oh.div_ceil(threads).max(1);
    std::thread::scope(|s| {
        for (b, chunk) in mid.chunks_mut(band * row_in).enumerate() {
            let ty = &ty;
            s.spawn(move || {
                let mut acc = vec![0u32; row_in];
                for (k, line) in chunk.chunks_mut(row_in).enumerate() {
                    let o = b * band + k;
                    acc.iter_mut().for_each(|a| *a = 1 << 5);
                    for j in 0..ty.k {
                        let wt = ty.weights[o * ty.k + j];
                        if wt == 0 {
                            continue;
                        }
                        let at = (y + ty.first[o] + j) * pitch + x * ch;
                        for (a, &p) in acc.iter_mut().zip(&src[at..at + row_in]) {
                            *a += p as u32 * wt;
                        }
                    }
                    // 8 bits de plus de précision : 0 à 65280
                    for (m, &a) in line.iter_mut().zip(&acc) {
                        *m = (a >> 6) as u16;
                    }
                }
            });
        }
    });
    // 2. en largeur, sur les lignes déjà réduites
    std::thread::scope(|s| {
        for (b, chunk) in out[..oh * row_out].chunks_mut(band * row_out).enumerate() {
            let (tx, mid) = (&tx, &mid);
            s.spawn(move || {
                for (k, line) in chunk.chunks_mut(row_out).enumerate() {
                    let row = &mid[(b * band + k) * row_in..(b * band + k + 1) * row_in];
                    for o in 0..ow {
                        let f = tx.first[o] * ch;
                        let wts = &tx.weights[o * tx.k..(o + 1) * tx.k];
                        for c in 0..ch {
                            let mut acc = 1u32 << 21;
                            for (j, &wt) in wts.iter().enumerate() {
                                acc += row[f + j * ch + c] as u32 * wt;
                            }
                            // retour en 8 bits (arrondi)
                            line[o * ch + c] = (acc >> 22).min(255) as u8;
                        }
                    }
                }
            });
        }
    });
}

/// Recadre (`crop` : x, y, largeur, hauteur, tous pairs) et réduit en `out` (pair) une image NV12 de
/// lignes de `pitch` octets dont le plan de luminance a `rows` lignes (les couleurs suivent). Écrit
/// l'image sans marge dans `dst` : `out.0 × out.1` octets de luminance, puis la moitié pour les couleurs.
pub fn crop_scale(src: &[u8], pitch: usize, rows: usize, crop: [usize; 4], out: (usize, usize), dst: &mut [u8]) {
    let [x, y, w, h] = crop;
    let (ow, oh) = out;
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 8);
    let (luma, chroma) = dst.split_at_mut(ow * oh);
    plane(src, pitch, (x, y, w, h), 1, (ow, oh), luma, threads);
    plane(&src[pitch * rows..], pitch, (x / 2, y / 2, w / 2, h / 2), 2, (ow / 2, oh / 2), chroma, threads);
}

/// Une image NV12 sans marge de `w` × `h` (pairs), tournée de `turn` degrés dans le sens des aiguilles
/// d'une montre : la luminance, puis les couleurs par paires (U et V).
pub fn turned(src: &[u8], w: usize, h: usize, turn: u32) -> Vec<u8> {
    let (luma, chroma) = src.split_at(w * h);
    let mut out = crate::vdec::turned(luma, w, h, turn);
    let pairs: Vec<[u8; 2]> = chroma.chunks_exact(2).map(|c| [c[0], c[1]]).collect();
    out.extend(crate::vdec::turned(&pairs, w / 2, h / 2, turn).into_iter().flatten());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turned_upright() {
        // 4 × 2, luminance 0 à 7 ; couleurs : deux paires
        let src = [0, 1, 2, 3, 4, 5, 6, 7, 10, 11, 20, 21];
        // un quart de tour à droite : la première ligne devient la dernière colonne
        assert_eq!(turned(&src, 4, 2, 90), [4, 0, 5, 1, 6, 2, 7, 3, 10, 11, 20, 21]);
        assert_eq!(turned(&src, 4, 2, 270), [3, 7, 2, 6, 1, 5, 0, 4, 20, 21, 10, 11]);
        assert_eq!(turned(&src, 4, 2, 180), [7, 6, 5, 4, 3, 2, 1, 0, 20, 21, 10, 11]);
        // quatre quarts de tour : l'image d'origine (plus grande qu'un carré de travail)
        let (w, h) = (70, 46);
        let big: Vec<u8> = (0..w * h * 3 / 2).map(|k| (k * 7 % 251) as u8).collect();
        let half = turned(&turned(&big, w, h, 90), h, w, 90);
        assert_eq!(half, turned(&big, w, h, 180));
        assert_eq!(turned(&turned(&half, w, h, 90), h, w, 90), big);
        assert_eq!(turned(&turned(&big, w, h, 90), h, w, 270), big);
    }

    /// Une image NV12 de `w` × `h` avec des lignes de `pitch` octets (et `extra` lignes de plus, comme un
    /// décodeur qui arrondit la hauteur) : luminance `f(x, y)`, couleurs `g(x, y)` (U) et 255 − g (V).
    fn image(w: usize, h: usize, pitch: usize, extra: usize, f: impl Fn(usize, usize) -> u8, g: impl Fn(usize, usize) -> u8) -> Vec<u8> {
        let rows = h + extra;
        let mut v = vec![7u8; pitch * rows * 3 / 2];
        for yy in 0..h {
            for xx in 0..w {
                v[yy * pitch + xx] = f(xx, yy);
            }
        }
        for yy in 0..h / 2 {
            for xx in 0..w / 2 {
                v[pitch * rows + yy * pitch + 2 * xx] = g(xx, yy);
                v[pitch * rows + yy * pitch + 2 * xx + 1] = 255 - g(xx, yy);
            }
        }
        v
    }

    #[test]
    fn plain_colour_stays_plain() {
        let src = image(1920, 1080, 2048, 8, |_, _| 117, |_, _| 90);
        for out in [(1280, 720), (854, 480), (960, 540), (1918, 1078), (100, 50)] {
            let mut dst = vec![0u8; out.0 * out.1 * 3 / 2];
            crop_scale(&src, 2048, 1088, [0, 0, 1920, 1080], out, &mut dst);
            assert!(dst[..out.0 * out.1].iter().all(|&p| p == 117), "{out:?} luma");
            let uv = &dst[out.0 * out.1..];
            assert!(uv.chunks(2).all(|c| c == [90, 165]), "{out:?} chroma");
        }
    }

    #[test]
    fn crop_only_is_an_exact_copy() {
        let src = image(1920, 1080, 1920, 0, |x, y| ((x * 7 + y * 3) % 251) as u8, |x, y| ((x + 2 * y) % 200) as u8);
        let (cx, cy, cw, ch) = (100, 40, 640, 360);
        let mut dst = vec![0u8; cw * ch * 3 / 2];
        crop_scale(&src, 1920, 1080, [cx, cy, cw, ch], (cw, ch), &mut dst);
        for y in 0..ch {
            for x in 0..cw {
                assert_eq!(dst[y * cw + x], ((((cx + x) * 7 + (cy + y) * 3) % 251) as u8));
            }
        }
        for y in 0..ch / 2 {
            for x in 0..cw / 2 {
                let g = ((cx / 2 + x) + 2 * (cy / 2 + y)) % 200;
                assert_eq!(&dst[cw * ch + y * cw + 2 * x..cw * ch + y * cw + 2 * x + 2], &[g as u8, 255 - g as u8]);
            }
        }
    }

    #[test]
    fn half_size_averages_pairs() {
        // une rampe horizontale : la moitié donne la moyenne des deux pixels voisins (à un près)
        let src = image(640, 360, 640, 0, |x, _| (x % 256) as u8, |_, _| 128);
        let mut dst = vec![0u8; 320 * 180 * 3 / 2];
        crop_scale(&src, 640, 360, [0, 0, 640, 360], (320, 180), &mut dst);
        for x in 1..120 {
            let want = ((2 * x) as f64 + 0.5) % 256.0;
            assert!((dst[90 * 320 + x] as f64 - want).abs() <= 1.0, "x {x}: {} vs {want}", dst[90 * 320 + x]);
        }
    }

    #[test]
    fn fine_stripes_turn_grey_without_aliasing() {
        // des rayures d'un pixel, réduites au tiers : du gris partout (pas de motif qui apparaît)
        let src = image(1200, 600, 1200, 0, |x, _| if x % 2 == 0 { 0 } else { 255 }, |_, _| 128);
        let mut dst = vec![0u8; 400 * 200 * 3 / 2];
        crop_scale(&src, 1200, 600, [0, 0, 1200, 600], (400, 200), &mut dst);
        let row = &dst[100 * 400..101 * 400];
        let (lo, hi) = (*row[2..398].iter().min().unwrap(), *row[2..398].iter().max().unwrap());
        // (le cas le plus dur : des rayures d'un pixel au tiers ; un simple « plus proche » donnerait 0 et 255)
        assert!(hi - lo <= 32 && (100..=150).contains(&lo), "{lo}..{hi}");
    }

    #[test]
    fn taps_sum_to_one() {
        for (s, d) in [(1920, 1280), (1080, 720), (1000, 3), (7, 7), (5, 4)] {
            let t = taps(s, d);
            for w in t.weights.chunks(t.k) {
                assert_eq!(w.iter().sum::<u32>(), ONE);
            }
            assert!(t.first.iter().all(|f| f + t.k <= s));
        }
    }
}

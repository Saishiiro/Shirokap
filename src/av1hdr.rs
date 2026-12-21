//! En-têtes AV1 : juste assez pour lire et corriger la taille maximale annoncée par la description de la
//! séquence (« sequence header »).
//!
//! L'encodeur AV1 de certaines cartes graphiques annonce une taille maximale arrondie (1920 × 1088) et
//! donne la vraie taille (1920 × 1080) dans chaque image : les images sont justes, mais des lecteurs et
//! les propriétés du fichier montrent la taille maximale. Elle peut être ramenée à celle des images, sur
//! le même nombre de bits (rien d'autre ne bouge), si aucune image ne prend la taille maximale.

/// Lecture bit à bit (bit de poids fort d'abord).
struct Bits<'a> {
    d: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn f(&mut self, n: usize) -> Option<u32> {
        let mut v = 0u64;
        for _ in 0..n {
            let byte = *self.d.get(self.at / 8)?;
            v = (v << 1) | ((byte >> (7 - self.at % 8)) & 1) as u64;
            self.at += 1;
        }
        u32::try_from(v).ok()
    }

    fn uvlc(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while self.f(1)? == 0 {
            zeros += 1;
            if zeros >= 32 {
                return None;
            }
        }
        if zeros == 0 {
            return Some(0);
        }
        Some(self.f(zeros)?.wrapping_add(((1u64 << zeros) - 1) as u32))
    }
}

/// Ce qu'il faut de la description de la séquence : la taille maximale (et où elle est, en bits depuis
/// le début du contenu), et de quoi lire l'en-tête des images.
#[derive(Debug, Clone, PartialEq)]
pub struct Seq {
    pub max: (u32, u32),
    w_at: usize,
    h_at: usize,
    w_bits: usize,
    h_bits: usize,
    id_len: Option<usize>,
    sct: u32,
    int_mv: u32,
    order_hint_bits: usize,
}

/// Lit la description de la séquence (contenu d'un OBU de type 1). None : une forme qu'on ne lit pas ici
/// (image fixe réduite, modèle de décodeur) ou abîmée.
pub fn seq(payload: &[u8]) -> Option<Seq> {
    let mut b = Bits { d: payload, at: 0 };
    let _profile = b.f(3)?;
    let _still = b.f(1)?;
    if b.f(1)? == 1 {
        return None; // reduced_still_picture_header
    }
    if b.f(1)? == 1 {
        // timing_info
        b.f(32)?;
        b.f(32)?;
        if b.f(1)? == 1 {
            b.uvlc()?;
        }
        if b.f(1)? == 1 {
            return None; // decoder_model_info_present_flag
        }
    }
    let delay = b.f(1)? == 1;
    let points = b.f(5)? + 1;
    for _ in 0..points {
        b.f(12)?;
        if b.f(5)? > 7 {
            b.f(1)?;
        }
        if delay && b.f(1)? == 1 {
            b.f(4)?;
        }
    }
    let w_bits = b.f(4)? as usize + 1;
    let h_bits = b.f(4)? as usize + 1;
    let w_at = b.at;
    let w = b.f(w_bits)? + 1;
    let h_at = b.at;
    let h = b.f(h_bits)? + 1;
    let id_len = if b.f(1)? == 1 {
        let delta = b.f(4)? as usize + 2;
        let extra = b.f(3)? as usize + 1;
        Some(delta + extra)
    } else {
        None
    };
    // superblocs 128, filtre intra, filtre des bords, puis les outils inter
    b.f(3)?;
    b.f(4)?;
    let order_hint = b.f(1)? == 1;
    if order_hint {
        b.f(2)?;
    }
    let sct = if b.f(1)? == 1 { 2 } else { b.f(1)? };
    let int_mv = if sct > 0 {
        if b.f(1)? == 1 {
            2
        } else {
            b.f(1)?
        }
    } else {
        2
    };
    let order_hint_bits = if order_hint { b.f(3)? as usize + 1 } else { 0 };
    Some(Seq { max: (w, h), w_at, h_at, w_bits, h_bits, id_len, sct, int_mv, order_hint_bits })
}

/// La taille d'une image, d'après son en-tête.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Size {
    /// l'image prend la taille maximale de la séquence
    Max,
    /// image clé (ou intra) : sa taille
    Given(u32, u32),
    /// image inter qui donne sa taille (la même qu'une image de référence, ou la sienne)
    Own,
}

/// La taille d'une image (contenu d'un OBU de type 3 ou 6). Some(None) : elle remontre une image déjà
/// décodée (pas de taille) ; None : illisible.
pub fn frame_size(s: &Seq, payload: &[u8]) -> Option<Option<Size>> {
    const KEY: u32 = 0;
    const INTRA_ONLY: u32 = 2;
    const SWITCH: u32 = 3;
    let mut b = Bits { d: payload, at: 0 };
    if b.f(1)? == 1 {
        return Some(None); // show_existing_frame
    }
    let kind = b.f(2)?;
    let show = b.f(1)? == 1;
    if !show {
        b.f(1)?; // showable_frame
    }
    let resilient = if kind == SWITCH || (kind == KEY && show) { true } else { b.f(1)? == 1 };
    b.f(1)?; // disable_cdf_update
    let sct = if s.sct == 2 { b.f(1)? } else { s.sct };
    let intra = kind == KEY || kind == INTRA_ONLY;
    if sct > 0 && s.int_mv == 2 {
        b.f(1)?; // force_integer_mv (lu même pour une image intra)
    }
    if let Some(n) = s.id_len {
        b.f(n)?; // current_frame_id
    }
    let given = if kind == SWITCH { true } else { b.f(1)? == 1 };
    if !given {
        return Some(Some(Size::Max));
    }
    if !intra {
        return Some(Some(Size::Own));
    }
    b.f(s.order_hint_bits)?;
    let refresh = if kind == KEY && show { 0xff } else { b.f(8)? };
    if refresh != 0xff && resilient && s.order_hint_bits > 0 {
        for _ in 0..8 {
            b.f(s.order_hint_bits)?;
        }
    }
    let w = b.f(s.w_bits)? + 1;
    let h = b.f(s.h_bits)? + 1;
    Some(Some(Size::Given(w, h)))
}

/// La description `payload` avec la taille maximale `w` × `h`, écrite à la place de l'ancienne sur le
/// même nombre de bits. None si elle n'y tient pas.
pub fn with_max(payload: &[u8], s: &Seq, w: u32, h: u32) -> Option<Vec<u8>> {
    if w == 0 || h == 0 || ((w - 1) as u64) >> s.w_bits != 0 || ((h - 1) as u64) >> s.h_bits != 0 {
        return None;
    }
    let mut out = payload.to_vec();
    if (s.h_at + s.h_bits).div_ceil(8) > out.len() {
        return None;
    }
    for (at, n, v) in [(s.w_at, s.w_bits, w - 1), (s.h_at, s.h_bits, h - 1)] {
        for i in 0..n {
            let p = at + i;
            let mask = 0x80u8 >> (p % 8);
            if (v >> (n - 1 - i)) & 1 == 1 {
                out[p / 8] |= mask;
            } else {
                out[p / 8] &= !mask;
            }
        }
    }
    Some(out)
}

/// L'en-tête d'un OBU au début de `d` : son type, la longueur de l'en-tête (taille comprise) et la taille
/// de son contenu (None : pas de taille, il va jusqu'au bout).
pub fn obu_header(d: &[u8]) -> Option<(u8, usize, Option<usize>)> {
    let h = *d.first()?;
    let kind = (h >> 3) & 15;
    let mut at = 1 + ((h >> 2) & 1) as usize;
    if (h >> 1) & 1 == 0 {
        return Some((kind, at, None));
    }
    let mut size = 0usize;
    for i in 0..8 {
        let byte = *d.get(at)?;
        at += 1;
        size |= ((byte & 0x7f) as usize) << (7 * i);
        if byte & 0x80 == 0 {
            return Some((kind, at, Some(size)));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Écrits par l'encodeur AV1 d'une carte graphique (1920 × 1080, 60 i/s) : la description de la
    /// séquence (1920 × 1088 annoncé), le début d'une image clé et celui d'une image inter.
    const SEQ: [u8; 15] = [0x00, 0x00, 0x00, 0x4e, 0xab, 0xbf, 0xc3, 0xfe, 0x00, 0x10, 0xcc, 0x80, 0x80, 0x80, 0x82];
    const KEY: [u8; 12] = [0x10, 0x00, 0x08, 0x0e, 0xff, 0x0d, 0xc9, 0xf8, 0x08, 0xff, 0xff, 0xff];
    const INTER: [u8; 10] = [0x30, 0x00, 0x0c, 0x08, 0xff, 0x10, 0x00, 0x10, 0x00, 0x0c];

    #[test]
    fn reads_and_fixes_the_max_size() {
        let s = seq(&SEQ).unwrap();
        assert_eq!(s.max, (1920, 1088));
        let fixed = with_max(&SEQ, &s, 1920, 1080).unwrap();
        let t = seq(&fixed).unwrap();
        assert_eq!(t.max, (1920, 1080));
        // rien d'autre ne change
        assert_eq!(Seq { max: s.max, ..t.clone() }, s);
        assert_eq!(fixed.len(), SEQ.len());
        let diff: Vec<usize> = (0..SEQ.len()).filter(|&i| SEQ[i] != fixed[i]).collect();
        assert!(diff.len() <= 2, "{diff:?}");
        // la même description que celle d'un enregistrement en 1080 (à la taille près)
        assert_eq!(with_max(&fixed, &t, 1920, 1088).unwrap(), SEQ.to_vec());
        // trop grand pour le nombre de bits : refusé
        assert!(with_max(&SEQ, &s, 4096, 1080).is_none());
    }

    #[test]
    fn frame_sizes() {
        let s = seq(&SEQ).unwrap();
        assert_eq!(frame_size(&s, &KEY), Some(Some(Size::Given(1920, 1080))));
        assert_eq!(frame_size(&s, &INTER), Some(Some(Size::Own)));
        // remontrer une image déjà décodée : pas de taille
        assert_eq!(frame_size(&s, &[0x80]), Some(None));
        // une image clé sans taille donnée prend la taille maximale : type 00, montrée, cdf 0, puis
        // (selon la séquence) les outils d'écran et le numéro de l'image, et « taille donnée » à 0
        let mut b = Bits { d: &KEY, at: 0 };
        b.f(5).unwrap();
        let sct = if s.sct == 2 { b.f(1).unwrap() } else { s.sct };
        if sct > 0 && s.int_mv == 2 {
            b.f(1).unwrap();
        }
        if let Some(n) = s.id_len {
            b.f(n).unwrap();
        }
        let given_at = b.at;
        let mut key_max = KEY.to_vec();
        key_max[given_at / 8] &= !(0x80 >> (given_at % 8));
        assert_eq!(frame_size(&s, &key_max), Some(Some(Size::Max)));
        // abîmée (trop courte) : illisible
        assert_eq!(frame_size(&s, &KEY[..2]), None);
    }

    #[test]
    fn obu_headers() {
        // séquence (type 1) avec taille 15 ; image (type 6) avec taille sur 2 octets ; avec extension
        assert_eq!(obu_header(&[0x0a, 15]), Some((1, 2, Some(15))));
        assert_eq!(obu_header(&[0x32, 0x81, 0x2d]), Some((6, 3, Some(5761))));
        assert_eq!(obu_header(&[0x36, 0x00, 0x92, 0x01]), Some((6, 4, Some(0x92))));
        assert_eq!(obu_header(&[0x30]), Some((6, 1, None)));
    }
}

//! Pistes audio d'un MP4. Seule la première (le mélange) reste « activée », comme le fait FFmpeg.
//! OBS active toutes les pistes d'un enregistrement ; avec les pistes séparées, les lecteurs de Windows
//! (Lecteur multimédia, Films et TV, Media Foundation) jouent alors la dernière : le micro seul. Les
//! autres pistes restent dans le fichier, intactes (les logiciels de montage les voient toutes) : seul un
//! bit de leur en-tête change.
//!
//! Aussi : la durée de chaque image de la vidéo, lue dans l'index (l'éditeur vidéo avance image par image).

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

/// Une boîte MP4 dans un bloc : son type, le début de son contenu et sa fin (relatifs au bloc).
pub(crate) struct Boxed {
    pub kind: [u8; 4],
    pub body: usize,
    pub end: usize,
}

/// Les boîtes qui se suivent dans `data` (entre `from` et `to`).
pub(crate) fn boxes(data: &[u8], from: usize, to: usize) -> Vec<Boxed> {
    let mut out = Vec::new();
    let mut p = from;
    while p + 8 <= to {
        let size32 = u32::from_be_bytes([data[p], data[p + 1], data[p + 2], data[p + 3]]) as usize;
        let kind = [data[p + 4], data[p + 5], data[p + 6], data[p + 7]];
        let (size, header) = match size32 {
            0 => (to - p, 8),
            1 if p + 16 <= to => {
                let mut b = [0u8; 8];
                b.copy_from_slice(&data[p + 8..p + 16]);
                (u64::from_be_bytes(b) as usize, 16)
            }
            1 => break,
            n => (n, 8),
        };
        if size < header || p + size > to {
            break;
        }
        out.push(Boxed { kind, body: p + header, end: p + size });
        p += size;
    }
    out
}

/// Dans le contenu d'une boîte « moov » : la position de l'octet des drapeaux de chaque piste audio à
/// désactiver (toutes sauf la première), et sa nouvelle valeur.
fn patches(moov: &[u8]) -> Vec<(usize, u8)> {
    let mut out = Vec::new();
    let mut audio = 0;
    for trak in boxes(moov, 0, moov.len()).into_iter().filter(|b| &b.kind == b"trak") {
        let inner = boxes(moov, trak.body, trak.end);
        let Some(tkhd) = inner.iter().find(|b| &b.kind == b"tkhd") else { continue };
        // type de la piste : mdia > hdlr (version et drapeaux, puis 4 octets, puis le type)
        let is_audio = inner.iter().filter(|b| &b.kind == b"mdia").any(|mdia| {
            boxes(moov, mdia.body, mdia.end).iter().any(|h| &h.kind == b"hdlr" && h.body + 12 <= h.end && &moov[h.body + 8..h.body + 12] == b"soun")
        });
        if !is_audio || tkhd.body + 4 > tkhd.end {
            continue;
        }
        // tkhd : version (1 octet) puis drapeaux (3 octets) ; « activée » = bit 0x000001
        let flag = tkhd.body + 3;
        if audio > 0 && moov[flag] & 1 != 0 {
            out.push((flag, moov[flag] & !1));
        }
        audio += 1;
    }
    out
}

/// Les boîtes « moov » du fichier (l'index : quelques Mo au plus), avec leur position.
pub(crate) fn moovs(f: &mut File) -> std::io::Result<Vec<(u64, u64, Vec<u8>)>> {
    let len = f.metadata()?.len();
    let mut out = Vec::new();
    let mut pos = 0u64;
    while pos + 8 <= len {
        let mut h = [0u8; 16];
        f.seek(SeekFrom::Start(pos))?;
        let n = if pos + 16 <= len { 16 } else { 8 };
        f.read_exact(&mut h[..n])?;
        let size32 = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as u64;
        let (size, header) = match size32 {
            0 => (len - pos, 8),
            1 if n == 16 => (u64::from_be_bytes([h[8], h[9], h[10], h[11], h[12], h[13], h[14], h[15]]), 16),
            1 => break,
            s => (s, 8),
        };
        if size < header || pos + size > len {
            break;
        }
        if &h[4..8] == b"moov" && size - header <= 256 << 20 {
            let mut moov = vec![0u8; (size - header) as usize];
            f.seek(SeekFrom::Start(pos + header))?;
            f.read_exact(&mut moov)?;
            out.push((pos, header, moov));
        }
        pos += size;
    }
    Ok(out)
}

pub(crate) fn be32(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(d.get(at..at + 4)?.try_into().ok()?))
}

/// Les pistes audio d'un « moov », dans l'ordre du fichier : numéro de piste et taille de leurs
/// premiers échantillons (au plus `max`).
fn audio_in(moov: &[u8], max: usize) -> Vec<(u32, Vec<u32>)> {
    let mut out = Vec::new();
    for trak in boxes(moov, 0, moov.len()).into_iter().filter(|b| &b.kind == b"trak") {
        let inner = boxes(moov, trak.body, trak.end);
        let Some(tkhd) = inner.iter().find(|b| &b.kind == b"tkhd") else { continue };
        // tkhd : version, drapeaux, deux dates (4 ou 8 octets chacune selon la version), puis le numéro
        let id_at = tkhd.body + 4 + if moov[tkhd.body] == 1 { 16 } else { 8 };
        let Some(id) = be32(moov, id_at) else { continue };
        let Some(mdia) = inner.iter().find(|b| &b.kind == b"mdia") else { continue };
        let mi = boxes(moov, mdia.body, mdia.end);
        if !mi.iter().any(|h| &h.kind == b"hdlr" && h.body + 12 <= h.end && &moov[h.body + 8..h.body + 12] == b"soun") {
            continue;
        }
        // mdia > minf > stbl > stsz : taille commune, nombre, puis une taille par échantillon
        let mut sizes = Vec::new();
        if let Some(minf) = mi.iter().find(|b| &b.kind == b"minf") {
            if let Some(stbl) = boxes(moov, minf.body, minf.end).into_iter().find(|b| &b.kind == b"stbl") {
                if let Some(stsz) = boxes(moov, stbl.body, stbl.end).into_iter().find(|b| &b.kind == b"stsz") {
                    let common = be32(moov, stsz.body + 4).unwrap_or(0);
                    let count = be32(moov, stsz.body + 8).unwrap_or(0) as usize;
                    for i in 0..count.min(max) {
                        let v = if common != 0 { Some(common) } else { be32(moov, stsz.body + 12 + 4 * i) };
                        match v {
                            Some(v) if stsz.body + 12 + 4 * i <= stsz.end => sizes.push(v),
                            _ => break,
                        }
                    }
                }
            }
        }
        out.push((id, sizes));
    }
    out
}

/// La première piste vidéo d'un « moov » : son unité de temps (par seconde) et la durée de chaque image,
/// dans cette unité (mdia > mdhd, et mdia > minf > stbl > stts : des paires nombre d'images, durée).
fn video_in(moov: &[u8]) -> Option<(u32, Vec<u32>)> {
    for trak in boxes(moov, 0, moov.len()).into_iter().filter(|b| &b.kind == b"trak") {
        let Some(mdia) = boxes(moov, trak.body, trak.end).into_iter().find(|b| &b.kind == b"mdia") else { continue };
        let mi = boxes(moov, mdia.body, mdia.end);
        if !mi.iter().any(|h| &h.kind == b"hdlr" && h.body + 12 <= h.end && &moov[h.body + 8..h.body + 12] == b"vide") {
            continue;
        }
        // mdhd : version, drapeaux, deux dates (4 ou 8 octets chacune selon la version), puis l'unité
        let mdhd = mi.iter().find(|b| &b.kind == b"mdhd")?;
        let scale = be32(moov, mdhd.body + 4 + if moov.get(mdhd.body) == Some(&1) { 16 } else { 8 }).filter(|&s| s > 0)?;
        let minf = mi.iter().find(|b| &b.kind == b"minf")?;
        let stbl = boxes(moov, minf.body, minf.end).into_iter().find(|b| &b.kind == b"stbl")?;
        let stts = boxes(moov, stbl.body, stbl.end).into_iter().find(|b| &b.kind == b"stts")?;
        let n = be32(moov, stts.body + 4)? as usize;
        let mut out = Vec::new();
        for i in 0..n {
            let at = stts.body + 8 + 8 * i;
            if at + 8 > stts.end {
                break;
            }
            let (count, delta) = (be32(moov, at)?, be32(moov, at + 4)?);
            // plus de 10 millions d'images (2 jours à 60 images par seconde) : un index abîmé
            if out.len() + count as usize > 10_000_000 {
                return None;
            }
            out.extend(std::iter::repeat_n(delta, count as usize));
        }
        return (!out.is_empty()).then_some((scale, out));
    }
    None
}

/// Le poids de la vidéo seule (stbl > stsz : la taille de chaque image), en octets.
fn video_bytes_in(moov: &[u8]) -> Option<u64> {
    for trak in boxes(moov, 0, moov.len()).into_iter().filter(|b| &b.kind == b"trak") {
        let Some(mdia) = boxes(moov, trak.body, trak.end).into_iter().find(|b| &b.kind == b"mdia") else { continue };
        let mi = boxes(moov, mdia.body, mdia.end);
        if !mi.iter().any(|h| &h.kind == b"hdlr" && h.body + 12 <= h.end && &moov[h.body + 8..h.body + 12] == b"vide") {
            continue;
        }
        let minf = mi.iter().find(|b| &b.kind == b"minf")?;
        let stbl = boxes(moov, minf.body, minf.end).into_iter().find(|b| &b.kind == b"stbl")?;
        let stsz = boxes(moov, stbl.body, stbl.end).into_iter().find(|b| &b.kind == b"stsz")?;
        // version et drapeaux, taille commune (0 : une taille par image), nombre d'images, tailles
        let (same, n) = (be32(moov, stsz.body + 4)?, be32(moov, stsz.body + 8)? as usize);
        if same != 0 {
            return Some(same as u64 * n as u64);
        }
        let end = (stsz.body + 12 + 4 * n).min(stsz.end);
        return Some((stsz.body + 12..end).step_by(4).filter_map(|at| be32(moov, at)).map(u64::from).sum());
    }
    None
}

/// Taille de chaque image de la vidéo (octets), d'après l'index.
fn video_sizes_in(moov: &[u8]) -> Option<Vec<u32>> {
    for trak in boxes(moov, 0, moov.len()).into_iter().filter(|b| &b.kind == b"trak") {
        let Some(mdia) = boxes(moov, trak.body, trak.end).into_iter().find(|b| &b.kind == b"mdia") else { continue };
        let mi = boxes(moov, mdia.body, mdia.end);
        if !mi.iter().any(|h| &h.kind == b"hdlr" && h.body + 12 <= h.end && &moov[h.body + 8..h.body + 12] == b"vide") {
            continue;
        }
        let minf = mi.iter().find(|b| &b.kind == b"minf")?;
        let stbl = boxes(moov, minf.body, minf.end).into_iter().find(|b| &b.kind == b"stbl")?;
        let stsz = boxes(moov, stbl.body, stbl.end).into_iter().find(|b| &b.kind == b"stsz")?;
        let (same, n) = (be32(moov, stsz.body + 4)?, be32(moov, stsz.body + 8)? as usize);
        if n > 10_000_000 {
            return None;
        }
        if same != 0 {
            return Some(vec![same; n]);
        }
        let end = (stsz.body + 12 + 4 * n).min(stsz.end);
        return Some((stsz.body + 12..end).step_by(4).filter_map(|at| be32(moov, at)).collect());
    }
    None
}

/// Le débit le plus haut de la vidéo sur une seconde (bits par seconde) : une image clé, un passage
/// qui bouge beaucoup… L'encodeur de l'éditeur doit pouvoir monter jusque-là pour garder la qualité.
pub fn video_peak_bitrate(path: &Path) -> Option<u64> {
    let mut f = File::open(path).ok()?;
    let all = moovs(&mut f).ok()?;
    let m = all.iter().map(|(_, _, m)| m).max_by_key(|m| video_in(m).map_or(0, |(_, d)| d.len()))?;
    let (scale, d) = video_in(m)?;
    let sizes = video_sizes_in(m)?;
    let (mut best, mut sum, mut j, mut span) = (0u64, 0u64, 0usize, 0u64);
    for (i, (&s, &dt)) in sizes.iter().zip(&d).enumerate() {
        sum += s as u64;
        span += dt as u64;
        // la fenêtre : une seconde au plus
        while span > scale as u64 && j < i {
            sum -= sizes[j] as u64;
            span -= d[j] as u64;
            j += 1;
        }
        best = best.max(sum);
    }
    (best > 0).then_some(best * 8)
}

/// La taille de l'image de la vidéo annoncée par le fichier (largeur, hauteur) : celle qu'on voit,
/// sans les lignes que le décodeur ajoute pour arrondir (1920 × 1088 décodé pour 1920 × 1080).
pub fn video_size(path: &Path) -> Option<(u32, u32)> {
    let mut f = File::open(path).ok()?;
    let all = moovs(&mut f).ok()?;
    for (_, _, moov) in &all {
        for trak in boxes(moov, 0, moov.len()).into_iter().filter(|b| &b.kind == b"trak") {
            let Some(mdia) = boxes(moov, trak.body, trak.end).into_iter().find(|b| &b.kind == b"mdia") else { continue };
            let mi = boxes(moov, mdia.body, mdia.end);
            if !mi.iter().any(|h| &h.kind == b"hdlr" && h.body + 12 <= h.end && &moov[h.body + 8..h.body + 12] == b"vide") {
                continue;
            }
            let minf = mi.iter().find(|b| &b.kind == b"minf")?;
            let stbl = boxes(moov, minf.body, minf.end).into_iter().find(|b| &b.kind == b"stbl")?;
            let stsd = boxes(moov, stbl.body, stbl.end).into_iter().find(|b| &b.kind == b"stsd")?;
            // version et drapeaux, nombre d'entrées, puis la première : 6 + 2 + 16 octets, largeur et hauteur
            let entry = boxes(moov, stsd.body + 8, stsd.end).into_iter().next()?;
            let at = entry.body + 24;
            let get16 = |i: usize| moov.get(i..i + 2).map(|b| u16::from_be_bytes([b[0], b[1]]) as u32);
            let (w, h) = (get16(at)?, get16(at + 2)?);
            return (w > 0 && h > 0).then_some((w, h));
        }
    }
    None
}

/// La taille de chaque image de la vidéo (octets), d'après l'index.
pub fn video_frame_sizes(path: &Path) -> Option<Vec<u32>> {
    let mut f = File::open(path).ok()?;
    let all = moovs(&mut f).ok()?;
    all.iter().filter_map(|(_, _, m)| video_sizes_in(m)).max_by_key(Vec::len)
}

/// Dans le contenu d'une boîte « moov » : la taille de l'image de la première piste vidéo à corriger en
/// `w` × `h` (position et nouvelle valeur des octets), dans sa description (stsd, 2 octets chacune) et
/// son en-tête (tkhd, 4 octets en virgule fixe 16.16 chacune).
fn size_patches(moov: &[u8], w: u32, h: u32) -> Vec<(usize, Vec<u8>)> {
    let mut out = Vec::new();
    for trak in boxes(moov, 0, moov.len()).into_iter().filter(|b| &b.kind == b"trak") {
        let inner = boxes(moov, trak.body, trak.end);
        let Some(mdia) = inner.iter().find(|b| &b.kind == b"mdia") else { continue };
        let mi = boxes(moov, mdia.body, mdia.end);
        if !mi.iter().any(|h| &h.kind == b"hdlr" && h.body + 12 <= h.end && &moov[h.body + 8..h.body + 12] == b"vide") {
            continue;
        }
        // stsd : version et drapeaux, nombre d'entrées, puis la première : 6 + 2 + 16 octets, largeur et hauteur
        let stsd = mi
            .iter()
            .filter(|b| &b.kind == b"minf")
            .flat_map(|minf| boxes(moov, minf.body, minf.end))
            .filter(|b| &b.kind == b"stbl")
            .flat_map(|stbl| boxes(moov, stbl.body, stbl.end))
            .find(|b| &b.kind == b"stsd");
        if let Some(entry) = stsd.and_then(|s| boxes(moov, s.body + 8, s.end).into_iter().next()) {
            let at = entry.body + 24;
            let want = [(w as u16).to_be_bytes(), (h as u16).to_be_bytes()].concat();
            if at + 4 <= entry.end && moov[at..at + 4] != want[..] {
                out.push((at, want));
            }
        }
        // tkhd : version 1 (dates et durée sur 8 octets) ou 0 : largeur et hauteur à la fin, en 16.16
        if let Some(tkhd) = inner.iter().find(|b| &b.kind == b"tkhd") {
            let at = tkhd.body + if moov[tkhd.body] == 1 { 88 } else { 76 };
            let want = [(w << 16).to_be_bytes(), (h << 16).to_be_bytes()].concat();
            if at + 8 <= tkhd.end && moov[at..at + 8] != want[..] {
                out.push((at, want));
            }
        }
        break;
    }
    out
}

/// Donne à la vidéo du fichier la taille `w` × `h` dans son index (celle de ses images). L'écriture MP4
/// de Windows y met parfois la taille arrondie de l'encodeur (1920 × 1088) alors que les images font
/// 1920 × 1080 : les propriétés du fichier l'affichaient, et certains lecteurs étiraient l'image.
/// Renvoie l'ancienne taille de la description si elle a changé.
pub fn fix_video_size(path: &Path, w: u32, h: u32) -> std::io::Result<Option<(u32, u32)>> {
    if w == 0 || h == 0 || w > u16::MAX as u32 || h > u16::MAX as u32 {
        return Ok(None);
    }
    let before = video_size(path);
    let mut f = File::options().read(true).write(true).open(path)?;
    let mut changed = false;
    for (pos, header, moov) in moovs(&mut f)? {
        for (off, v) in size_patches(&moov, w, h) {
            f.seek(SeekFrom::Start(pos + header + off as u64))?;
            f.write_all(&v)?;
            changed = true;
        }
    }
    if changed {
        f.flush()?;
    }
    Ok(before.filter(|&b| changed && b != (w, h)))
}

/// La première piste vidéo d'un « moov » : chaque échantillon (position dans le fichier, taille) d'après
/// l'index (stsz, stsc, stco ou co64), et le contenu de sa description AV1 (av1C : début et fin dans le
/// « moov ») si c'est de l'AV1.
type Samples = (Vec<(u64, u32)>, Option<(usize, usize)>);
fn video_samples_in(moov: &[u8]) -> Option<Samples> {
    for trak in boxes(moov, 0, moov.len()).into_iter().filter(|b| &b.kind == b"trak") {
        let Some(mdia) = boxes(moov, trak.body, trak.end).into_iter().find(|b| &b.kind == b"mdia") else { continue };
        let mi = boxes(moov, mdia.body, mdia.end);
        if !mi.iter().any(|h| &h.kind == b"hdlr" && h.body + 12 <= h.end && &moov[h.body + 8..h.body + 12] == b"vide") {
            continue;
        }
        let minf = mi.iter().find(|b| &b.kind == b"minf")?;
        let st = boxes(moov, minf.body, minf.end).into_iter().find(|b| &b.kind == b"stbl")?;
        let kids = boxes(moov, st.body, st.end);
        let find = |k: &[u8; 4]| kids.iter().find(|b| &b.kind == k);
        // av1C : dans la première description (av01), après ses 78 octets de champs
        let av1c = find(b"stsd")
            .and_then(|s| boxes(moov, s.body + 8, s.end).into_iter().next())
            .filter(|e| &e.kind == b"av01")
            .and_then(|e| boxes(moov, e.body + 78, e.end).into_iter().find(|b| &b.kind == b"av1C"))
            .map(|b| (b.body, b.end));
        let sizes = video_sizes_in(moov)?;
        // stsc : premier morceau, échantillons par morceau (et description), par groupes de morceaux
        let stsc = find(b"stsc")?;
        let groups: Vec<(u32, u32)> = (0..be32(moov, stsc.body + 4)? as usize).map_while(|i| Some((be32(moov, stsc.body + 8 + 12 * i)?, be32(moov, stsc.body + 12 + 12 * i)?))).collect();
        let chunks: Vec<u64> = if let Some(c) = find(b"stco") {
            (0..be32(moov, c.body + 4)? as usize).map_while(|i| be32(moov, c.body + 8 + 4 * i).map(u64::from)).collect()
        } else {
            let c = find(b"co64")?;
            (0..be32(moov, c.body + 4)? as usize).map_while(|i| Some((be32(moov, c.body + 8 + 8 * i)? as u64) << 32 | be32(moov, c.body + 12 + 8 * i)? as u64)).collect()
        };
        let mut out = Vec::with_capacity(sizes.len());
        let mut k = 0;
        for (ci, &start) in chunks.iter().enumerate() {
            let per = groups.iter().rev().find(|g| g.0 as usize <= ci + 1).map_or(0, |g| g.1);
            let mut at = start;
            for _ in 0..per {
                let &s = sizes.get(k)?;
                out.push((at, s));
                at += s as u64;
                k += 1;
            }
        }
        return (k == sizes.len()).then_some((out, av1c));
    }
    None
}

fn read_at(f: &mut File, at: u64, buf: &mut [u8]) -> std::io::Result<()> {
    f.seek(SeekFrom::Start(at))?;
    f.read_exact(buf)
}

/// AV1 : ramène la taille maximale annoncée par la description de la séquence (dans l'index et dans le
/// flux, avant chaque image clé) à `w` × `h`, la taille des images. L'encodeur AV1 de certaines cartes
/// graphiques y met une taille arrondie (1920 × 1088) et donne la vraie dans chaque image : des lecteurs
/// et les propriétés du fichier montraient la taille arrondie. Seulement si chaque image donne sa taille
/// (aucune ne prend la taille maximale) et si les images clés font bien `w` × `h` ; rien ne bouge sinon.
/// Renvoie l'ancienne taille maximale si elle a changé ; Err : pourquoi rien n'a changé.
pub fn fix_av1_size(path: &Path, w: u32, h: u32) -> Result<Option<(u32, u32)>, String> {
    use crate::av1hdr::{frame_size, obu_header, seq, with_max, Size};
    let mut f = File::options().read(true).write(true).open(path).map_err(|e| e.to_string())?;
    let all = moovs(&mut f).map_err(|e| e.to_string())?;
    let Some((pos, header, moov)) = all.into_iter().max_by_key(|(_, _, m)| video_sizes_in(m).map_or(0, |v| v.len())) else { return Ok(None) };
    let Some((samples, Some((ab, ae)))) = video_samples_in(&moov) else { return Ok(None) };
    // av1C : 4 octets, puis les OBU de description (la séquence d'abord)
    let cfg = moov.get(ab + 4..ae).ok_or("short av1C")?;
    let (kind, hl, size) = obu_header(cfg).ok_or("av1C: no OBU")?;
    let size = size.unwrap_or(cfg.len().saturating_sub(hl));
    let payload = cfg.get(hl..hl + size).filter(|_| kind == 1).ok_or("av1C: no sequence header")?;
    let s = seq(payload).ok_or("av1C: sequence header not read")?;
    if s.max == (w, h) {
        return Ok(None);
    }
    let mut patches = vec![(pos + header + (ab + 4 + hl) as u64, with_max(payload, &s, w, h).ok_or("size does not fit")?)];
    // chaque échantillon : les descriptions qu'il répète (corrigées aussi), la taille de chaque image
    let mut cur = s.clone();
    let (mut keys, mut frames) = (0, 0);
    for &(off, len) in &samples {
        let end = off + len as u64;
        let mut at = off;
        while at < end {
            let mut hb = [0u8; 10];
            let n = ((end - at) as usize).min(hb.len());
            read_at(&mut f, at, &mut hb[..n]).map_err(|e| e.to_string())?;
            let (kind, hl, size) = obu_header(&hb[..n]).ok_or("OBU not read")?;
            let body = at + hl as u64;
            let size = size.map_or(end.saturating_sub(body), |s| s as u64);
            if body + size > end {
                return Err("OBU past its sample".into());
            }
            match kind {
                1 => {
                    let mut p = vec![0u8; size.min(256) as usize];
                    read_at(&mut f, body, &mut p).map_err(|e| e.to_string())?;
                    let s2 = seq(&p).ok_or("sequence header not read")?;
                    patches.push((body, with_max(&p, &s2, w, h).ok_or("size does not fit")?));
                    cur = s2;
                }
                3 | 6 => {
                    let mut p = vec![0u8; size.min(64) as usize];
                    read_at(&mut f, body, &mut p).map_err(|e| e.to_string())?;
                    match frame_size(&cur, &p) {
                        None => return Err("frame header not read".into()),
                        Some(Some(Size::Max)) => return Err("a frame takes the max size".into()),
                        Some(Some(Size::Given(gw, gh))) if (gw, gh) != (w, h) => return Err(format!("a key frame is {gw} x {gh}")),
                        Some(Some(Size::Given(..))) => keys += 1,
                        _ => {}
                    }
                    frames += 1;
                }
                _ => {}
            }
            at = body + size;
        }
    }
    if keys == 0 || frames == 0 {
        return Err("no key frame found".into());
    }
    for (at, v) in patches {
        f.seek(SeekFrom::Start(at)).map_err(|e| e.to_string())?;
        f.write_all(&v).map_err(|e| e.to_string())?;
    }
    f.flush().map_err(|e| e.to_string())?;
    Ok(Some(s.max))
}

/// Le débit moyen de la vidéo seule (bits par seconde), d'après l'index : son poids et sa durée.
pub fn video_bitrate(path: &Path) -> Option<u64> {
    let mut f = File::open(path).ok()?;
    let all = moovs(&mut f).ok()?;
    let m = all.iter().map(|(_, _, m)| m).max_by_key(|m| video_in(m).map_or(0, |(_, d)| d.len()))?;
    let (scale, d) = video_in(m)?;
    let secs = d.iter().map(|&x| x as f64).sum::<f64>() / scale as f64;
    let bytes = video_bytes_in(m)?;
    (secs > 0.0).then(|| (bytes as f64 * 8.0 / secs) as u64)
}

/// La durée de chaque image de la vidéo, dans l'unité de temps du fichier (par seconde), lue dans le
/// dernier index complet. None pour un fichier qui n'est pas un MP4, ou en fragments.
pub fn video_timing(path: &Path) -> Option<(u32, Vec<u32>)> {
    let mut f = File::open(path).ok()?;
    let all = moovs(&mut f).ok()?;
    all.iter().filter_map(|(_, _, m)| video_in(m)).max_by_key(|(_, d)| d.len())
}

/// Les pistes audio du fichier, dans l'ordre du fichier : numéro de piste et taille de leurs premiers
/// échantillons (au plus `max` ; aucune pour un fichier en fragments, dont l'index est ailleurs).
pub fn audio_tracks(path: &Path, max: usize) -> Option<Vec<(u32, Vec<u32>)>> {
    let mut f = File::open(path).ok()?;
    let all = moovs(&mut f).ok()?;
    // le dernier index complet (un enregistrement fini en a un, après celui du début)
    all.iter().map(|(_, _, m)| audio_in(m, max)).filter(|t| !t.is_empty()).max_by_key(|t| t.iter().map(|(_, s)| s.len()).sum::<usize>())
}

/// Désactive les pistes audio après la première, dans le fichier même. Renvoie le nombre de pistes
/// changées (0 : rien à faire, une seule piste ou déjà ainsi).
pub fn first_audio_only(path: &Path) -> std::io::Result<usize> {
    let mut f = File::options().read(true).write(true).open(path)?;
    let mut changed = 0;
    for (pos, header, moov) in moovs(&mut f)? {
        for (off, v) in patches(&moov) {
            f.seek(SeekFrom::Start(pos + header + off as u64))?;
            f.write_all(&[v])?;
            changed += 1;
        }
    }
    if changed > 0 {
        f.flush()?;
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bx(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut v = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        v.extend_from_slice(kind);
        v.extend_from_slice(body);
        v
    }

    fn trak(handler: &[u8; 4], flags: u8) -> Vec<u8> {
        let mut tkhd = vec![0, 0, 0, flags];
        tkhd.extend_from_slice(&[0u8; 80]);
        let mut hdlr = vec![0u8; 8];
        hdlr.extend_from_slice(handler);
        hdlr.extend_from_slice(&[0u8; 12]);
        let mdia = bx(b"mdia", &[bx(b"mdhd", &[0u8; 24]), bx(b"hdlr", &hdlr)].concat());
        bx(b"trak", &[bx(b"tkhd", &tkhd), mdia].concat())
    }

    fn file(traks: &[Vec<u8>]) -> Vec<u8> {
        let moov = bx(b"moov", &[bx(b"mvhd", &[0u8; 100]), traks.concat()].concat());
        [bx(b"ftyp", b"isom\0\0\0\0isom"), bx(b"mdat", &[7u8; 1000]), moov].concat()
    }

    /// Les drapeaux de chaque piste, dans l'ordre.
    fn flags(data: &[u8]) -> Vec<u8> {
        let top = boxes(data, 0, data.len());
        let moov = top.iter().find(|b| &b.kind == b"moov").unwrap();
        boxes(data, moov.body, moov.end)
            .iter()
            .filter(|b| &b.kind == b"trak")
            .map(|t| {
                let tk = boxes(data, t.body, t.end).into_iter().find(|b| &b.kind == b"tkhd").unwrap();
                data[tk.body + 3]
            })
            .collect()
    }

    #[test]
    fn only_the_first_audio_track_stays_enabled() {
        let dir = std::env::temp_dir().join(format!("shirokap-mp4-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("rec.mp4");
        // vidéo, puis trois pistes audio toutes activées (comme OBS)
        std::fs::write(&p, file(&[trak(b"vide", 3), trak(b"soun", 3), trak(b"soun", 3), trak(b"soun", 3)])).unwrap();
        assert_eq!(first_audio_only(&p).unwrap(), 2);
        assert_eq!(flags(&std::fs::read(&p).unwrap()), vec![3, 3, 2, 2]);
        // une deuxième fois : plus rien à faire
        assert_eq!(first_audio_only(&p).unwrap(), 0);
        // une seule piste audio : rien ne change
        std::fs::write(&p, file(&[trak(b"vide", 3), trak(b"soun", 3)])).unwrap();
        assert_eq!(first_audio_only(&p).unwrap(), 0);
        assert_eq!(flags(&std::fs::read(&p).unwrap()), vec![3, 3]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn audio_tracks_in_file_order() {
        // une piste : tkhd (version 0, numéro au bout de 12 octets), mdia > hdlr + minf > stbl > stsz
        fn trak(id: u32, handler: &[u8; 4], sizes: &[u32]) -> Vec<u8> {
            let mut tkhd = vec![0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0];
            tkhd.extend_from_slice(&id.to_be_bytes());
            tkhd.extend_from_slice(&[0u8; 68]);
            let mut hdlr = vec![0u8; 8];
            hdlr.extend_from_slice(handler);
            hdlr.extend_from_slice(&[0u8; 12]);
            let mut stsz = vec![0u8; 4];
            stsz.extend_from_slice(&0u32.to_be_bytes());
            stsz.extend_from_slice(&(sizes.len() as u32).to_be_bytes());
            for v in sizes {
                stsz.extend_from_slice(&v.to_be_bytes());
            }
            let minf = bx(b"minf", &bx(b"stbl", &bx(b"stsz", &stsz)));
            let mdia = bx(b"mdia", &[bx(b"hdlr", &hdlr), minf].concat());
            bx(b"trak", &[bx(b"tkhd", &tkhd), mdia].concat())
        }
        let dir = std::env::temp_dir().join(format!("shirokap-mp4b-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("rec.mp4");
        std::fs::write(&p, file(&[trak(1, b"vide", &[9, 9]), trak(2, b"soun", &[5, 6, 7]), trak(3, b"soun", &[5, 8]), trak(4, b"soun", &[4])])).unwrap();
        assert_eq!(audio_tracks(&p, 10).unwrap(), vec![(2, vec![5, 6, 7]), (3, vec![5, 8]), (4, vec![4])]);
        assert_eq!(audio_tracks(&p, 2).unwrap()[0], (2, vec![5, 6]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn video_size_fixed_in_the_index() {
        // une piste vidéo : tkhd (version 0, 1920 × 1080 en 16.16), mdia > hdlr + minf > stbl > stsd (av01
        // 1920 × 1088)
        fn trak(handler: &[u8; 4], h_entry: u16) -> Vec<u8> {
            let mut tkhd = vec![0u8; 84];
            tkhd[76..80].copy_from_slice(&(1920u32 << 16).to_be_bytes());
            tkhd[80..84].copy_from_slice(&(1080u32 << 16).to_be_bytes());
            let mut hdlr = vec![0u8; 8];
            hdlr.extend_from_slice(handler);
            hdlr.extend_from_slice(&[0u8; 12]);
            let mut entry = vec![0u8; 78];
            entry[24..26].copy_from_slice(&1920u16.to_be_bytes());
            entry[26..28].copy_from_slice(&h_entry.to_be_bytes());
            let mut stsd = vec![0, 0, 0, 0, 0, 0, 0, 1];
            stsd.extend(bx(b"av01", &entry));
            let minf = bx(b"minf", &bx(b"stbl", &bx(b"stsd", &stsd)));
            let mdia = bx(b"mdia", &[bx(b"hdlr", &hdlr), minf].concat());
            bx(b"trak", &[bx(b"tkhd", &tkhd), mdia].concat())
        }
        let dir = std::env::temp_dir().join(format!("shirokap-mp4d-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("rec.mp4");
        std::fs::write(&p, file(&[trak(b"soun", 7), trak(b"vide", 1088)])).unwrap();
        assert_eq!(video_size(&p), Some((1920, 1088)));
        assert_eq!(fix_video_size(&p, 1920, 1080).unwrap(), Some((1920, 1088)));
        assert_eq!(video_size(&p), Some((1920, 1080)));
        // déjà juste : rien ne change
        let before = std::fs::read(&p).unwrap();
        assert_eq!(fix_video_size(&p, 1920, 1080).unwrap(), None);
        assert_eq!(std::fs::read(&p).unwrap(), before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn video_frame_durations() {
        // une piste vidéo : mdia > hdlr, mdhd (version 0 : unité au bout de 12 octets), minf > stbl > stts
        fn trak(handler: &[u8; 4], scale: u32, stts: &[(u32, u32)]) -> Vec<u8> {
            let mut hdlr = vec![0u8; 8];
            hdlr.extend_from_slice(handler);
            hdlr.extend_from_slice(&[0u8; 12]);
            let mut mdhd = vec![0u8; 12];
            mdhd.extend_from_slice(&scale.to_be_bytes());
            mdhd.extend_from_slice(&[0u8; 8]);
            let mut st = vec![0u8; 4];
            st.extend_from_slice(&(stts.len() as u32).to_be_bytes());
            for (c, d) in stts {
                st.extend_from_slice(&c.to_be_bytes());
                st.extend_from_slice(&d.to_be_bytes());
            }
            let minf = bx(b"minf", &bx(b"stbl", &bx(b"stts", &st)));
            let mdia = bx(b"mdia", &[bx(b"mdhd", &mdhd), bx(b"hdlr", &hdlr), minf].concat());
            bx(b"trak", &mdia)
        }
        let dir = std::env::temp_dir().join(format!("shirokap-mp4c-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("rec.mp4");
        std::fs::write(&p, file(&[trak(b"soun", 48000, &[(5, 1024)]), trak(b"vide", 90000, &[(3, 1500), (1, 3000)])])).unwrap();
        assert_eq!(video_timing(&p).unwrap(), (90000, vec![1500, 1500, 1500, 3000]));
        std::fs::write(&p, file(&[trak(b"soun", 48000, &[(5, 1024)])])).unwrap();
        assert_eq!(video_timing(&p), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

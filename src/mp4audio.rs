//! Copie du son d'un MP4 sans le décoder (« copie de flux », comme FFmpeg) : les paquets AAC des
//! morceaux gardés sont recopiés tels quels dans un petit MP4 par piste, avec la description d'origine de
//! la piste (stsd : format et réglages du décodeur, octet pour octet), puis ajoutés à la vidéo exportée
//! (`mp4join.rs`). Rien ne passe par l'écriture MP4 de Windows, qui rendait chez certains un son
//! illisible en recopiant des paquets.

use crate::mp4tracks::{be32, boxes, moovs};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

/// Un paquet de son : position dans le fichier, taille, début et durée dans le temps du film (secondes).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Packet {
    pub off: u64,
    pub size: u32,
    pub start: f64,
    pub dur: f64,
}

/// Une piste audio de la source : sa description (la boîte stsd entière), son unité de temps, ses paquets.
pub struct Track {
    stsd: Vec<u8>,
    pub timescale: u32,
    pub packets: Vec<Packet>,
}

fn be64(d: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(d.get(at..at + 8)?.try_into().ok()?))
}

/// Les pistes audio du fichier, dans l'ordre du fichier (le mélange d'abord). Err : pourquoi elles ne
/// peuvent pas être recopiées (pas de l'AAC, liste de montage compliquée, index illisible…).
pub fn tracks(path: &Path) -> Result<Vec<Track>, String> {
    let mut f = File::open(path).map_err(|e| e.to_string())?;
    let all = moovs(&mut f).map_err(|e| e.to_string())?;
    // le dernier index complet (un enregistrement fini en a un, après celui du début)
    let (_, _, m) = all.last().ok_or("no index")?;
    let m = m.as_slice();
    let top = boxes(m, 0, m.len());
    let mvhd = top.iter().find(|b| &b.kind == b"mvhd").ok_or("no mvhd")?;
    let movie_ts = be32(m, mvhd.body + if m[mvhd.body] == 1 { 20 } else { 12 }).filter(|&t| t > 0).ok_or("mvhd")?;
    let mut out = Vec::new();
    for trak in top.iter().filter(|b| &b.kind == b"trak") {
        let kids = boxes(m, trak.body, trak.end);
        let Some(mdia) = kids.iter().find(|b| &b.kind == b"mdia") else { continue };
        let mi = boxes(m, mdia.body, mdia.end);
        if !mi.iter().any(|h| &h.kind == b"hdlr" && h.body + 12 <= h.end && &m[h.body + 8..h.body + 12] == b"soun") {
            continue;
        }
        let mdhd = mi.iter().find(|b| &b.kind == b"mdhd").ok_or("no mdhd")?;
        let ts = be32(m, mdhd.body + if m[mdhd.body] == 1 { 20 } else { 12 }).filter(|&t| t > 0).ok_or("mdhd")?;
        // liste de montage : rien, un segment, ou un vide puis un segment (décalage au début)
        let (mut shift, mut media0) = (0.0f64, 0i64);
        if let Some(edts) = kids.iter().find(|b| &b.kind == b"edts") {
            let elst = boxes(m, edts.body, edts.end).into_iter().find(|b| &b.kind == b"elst").ok_or("edts without elst")?;
            let v1 = m[elst.body] == 1;
            let n = be32(m, elst.body + 4).ok_or("elst")? as usize;
            let mut entries = Vec::new();
            for i in 0..n {
                let at = elst.body + 8 + i * if v1 { 20 } else { 12 };
                let (dur, mt) = if v1 { (be64(m, at).ok_or("elst")?, be64(m, at + 8).ok_or("elst")? as i64) } else { (be32(m, at).ok_or("elst")? as u64, be32(m, at + 4).ok_or("elst")? as i32 as i64) };
                entries.push((dur, mt));
            }
            match entries.as_slice() {
                [] => {}
                [(_, mt)] if *mt >= 0 => media0 = *mt,
                [(d, -1), (_, mt)] if *mt >= 0 => {
                    shift = *d as f64 / movie_ts as f64;
                    media0 = *mt;
                }
                _ => return Err("edit list not supported".into()),
            }
        }
        let minf = mi.iter().find(|b| &b.kind == b"minf").ok_or("no minf")?;
        let stbl = boxes(m, minf.body, minf.end).into_iter().find(|b| &b.kind == b"stbl").ok_or("no stbl")?;
        let st = boxes(m, stbl.body, stbl.end);
        let find = |k: &[u8; 4]| st.iter().find(|b| &b.kind == k);
        if find(b"ctts").is_some() {
            return Err("audio with composition offsets".into());
        }
        let stsd = find(b"stsd").ok_or("no stsd")?;
        // une seule description, de l'AAC (mp4a)
        if be32(m, stsd.body + 4) != Some(1) || boxes(m, stsd.body + 8, stsd.end).first().map(|e| &e.kind) != Some(b"mp4a") {
            return Err("not AAC".into());
        }
        // stsd entière, en-tête compris (8 octets avant son contenu : la taille tient sur 4 octets)
        let stsd_box = m.get(stsd.body - 8..stsd.end).ok_or("stsd")?.to_vec();
        // tailles
        let stsz = find(b"stsz").ok_or("no stsz")?;
        let (same, n) = (be32(m, stsz.body + 4).ok_or("stsz")?, be32(m, stsz.body + 8).ok_or("stsz")? as usize);
        if n > 50_000_000 {
            return Err("too many packets".into());
        }
        let sizes: Vec<u32> = if same != 0 { vec![same; n] } else { (0..n).map(|i| be32(m, stsz.body + 12 + 4 * i)).collect::<Option<_>>().ok_or("stsz")? };
        // durées
        let stts = find(b"stts").ok_or("no stts")?;
        let mut durs = Vec::with_capacity(n);
        for i in 0..be32(m, stts.body + 4).ok_or("stts")? as usize {
            let (count, delta) = (be32(m, stts.body + 8 + 8 * i).ok_or("stts")?, be32(m, stts.body + 12 + 8 * i).ok_or("stts")?);
            if durs.len() + count as usize > n {
                return Err("stts longer than stsz".into());
            }
            durs.extend(std::iter::repeat_n(delta, count as usize));
        }
        if durs.len() != n {
            return Err("stts and stsz disagree".into());
        }
        // positions : morceaux (stco ou co64) et échantillons par morceau (stsc)
        let stsc = find(b"stsc").ok_or("no stsc")?;
        let groups: Vec<(u32, u32)> = (0..be32(m, stsc.body + 4).ok_or("stsc")? as usize).map(|i| Some((be32(m, stsc.body + 8 + 12 * i)?, be32(m, stsc.body + 12 + 12 * i)?))).collect::<Option<_>>().ok_or("stsc")?;
        let chunks: Vec<u64> = if let Some(c) = find(b"stco") {
            (0..be32(m, c.body + 4).ok_or("stco")? as usize).map(|i| be32(m, c.body + 8 + 4 * i).map(u64::from)).collect::<Option<_>>().ok_or("stco")?
        } else {
            let c = find(b"co64").ok_or("no stco")?;
            (0..be32(m, c.body + 4).ok_or("co64")? as usize).map(|i| be64(m, c.body + 8 + 8 * i)).collect::<Option<_>>().ok_or("co64")?
        };
        let mut packets = Vec::with_capacity(n);
        let mut media = 0i64;
        for (ci, &start) in chunks.iter().enumerate() {
            let per = groups.iter().rev().find(|g| g.0 as usize <= ci + 1).map_or(0, |g| g.1);
            let mut at = start;
            for _ in 0..per {
                let k = packets.len();
                if k >= n {
                    break;
                }
                let t = shift + (media - media0) as f64 / ts as f64;
                packets.push(Packet { off: at, size: sizes[k], start: t, dur: durs[k] as f64 / ts as f64 });
                at += sizes[k] as u64;
                media += durs[k] as i64;
            }
        }
        if packets.len() != n {
            return Err("stsc and stsz disagree".into());
        }
        out.push(Track { stsd: stsd_box, timescale: ts, packets });
    }
    Ok(out)
}

fn bx(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut v = ((body.len() + 8) as u32).to_be_bytes().to_vec();
    v.extend_from_slice(kind);
    v.extend_from_slice(body);
    v
}

/// Paquets par morceau du fichier écrit (environ 0,7 s de son), comme les autres logiciels : un seul
/// morceau de plusieurs mégaoctets est permis mais inhabituel.
const PER_CHUNK: usize = 32;

/// Écrit dans `out` un MP4 avec une seule piste : les paquets `kept` de la piste `t` de `src`, chacun à
/// sa place dans le résultat (`at`, secondes, dans l'ordre). Les paquets se suivent ; un écart (trou
/// dans la source) allonge le paquet d'avant, un décalage au début devient un segment vide.
pub fn write(src: &Path, t: &Track, kept: &[(usize, f64)], out: &Path) -> io::Result<()> {
    let ts = t.timescale as f64;
    let units = |s: f64| (s * ts).round().max(0.0) as u64;
    let mut f = File::open(src)?;
    let mut data = Vec::new();
    let mut sizes = Vec::with_capacity(kept.len());
    let mut deltas: Vec<u32> = Vec::with_capacity(kept.len());
    for (j, &(k, at)) in kept.iter().enumerate() {
        let p = t.packets.get(k).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "packet"))?;
        let from = data.len();
        data.resize(from + p.size as usize, 0);
        f.seek(SeekFrom::Start(p.off))?;
        f.read_exact(&mut data[from..])?;
        sizes.push(p.size);
        let next = kept.get(j + 1).map_or(units(at) + units(p.dur).max(1), |&(_, b)| units(b));
        deltas.push(next.saturating_sub(units(at)).clamp(1, u32::MAX as u64) as u32);
    }
    save(t, &data, &sizes, &deltas, units(kept.first().map_or(0.0, |k| k.1)), out)
}

/// Un paquet AAC (LC, 1024 échantillons) de silence, en stéréo et en mono.
const SILENT_STEREO: [u8; 9] = [0x21, 0x00, 0x49, 0x90, 0x02, 0x19, 0x00, 0x23, 0x80];
const SILENT_MONO: [u8; 6] = [0x00, 0xc8, 0x00, 0x80, 0x23, 0x80];

/// Écrit dans `out` une piste silencieuse de `secs` secondes, du même format que la piste `t` : quelques
/// octets par paquet, rien n'est encodé. Err : un format dont on ne connaît pas le silence.
pub fn silence(t: &Track, secs: f64, out: &Path) -> io::Result<()> {
    let no = || io::Error::new(io::ErrorKind::Unsupported, "no silence for this format");
    let packet: &[u8] = match aac_config(&t.stsd) {
        Some((2, 2)) => &SILENT_STEREO,
        Some((2, 1)) => &SILENT_MONO,
        _ => return Err(no()),
    };
    // la durée d'un paquet : celle de presque tous ceux de la piste
    let mid = t.packets.get(t.packets.len() / 2).ok_or_else(no)?;
    let dur = (mid.dur * t.timescale as f64).round().max(1.0) as u32;
    let n = ((secs * t.timescale as f64 / dur as f64).ceil().max(1.0)) as usize;
    save(t, &packet.repeat(n), &vec![packet.len() as u32; n], &vec![dur; n], 0, out)
}

/// Les pistes audio de `path` (dans l'ordre du fichier) coupées à l'export : rien que des paquets de silence
/// écrits par `silence`. Vide si le fichier ne se lit pas ainsi.
pub fn muted(path: &Path) -> Vec<bool> {
    let Ok(list) = tracks(path) else { return Vec::new() };
    let Ok(mut f) = File::open(path) else { return Vec::new() };
    list.iter()
        .map(|t| {
            let Some(first) = t.packets.first() else { return false };
            let Some(want) = [&SILENT_STEREO[..], &SILENT_MONO[..]].into_iter().find(|s| s.len() == first.size as usize) else { return false };
            // toutes les tailles, et le contenu de la première, du milieu et de la dernière
            let n = t.packets.len();
            t.packets.iter().all(|p| p.size == first.size)
                && [0, n / 2, n - 1].iter().all(|&i| {
                    let mut got = vec![0u8; want.len()];
                    f.seek(SeekFrom::Start(t.packets[i].off)).is_ok() && f.read_exact(&mut got).is_ok() && got == want
                })
        })
        .collect()
}

/// Le type d'AAC (2 : LC) et le nombre de canaux, lus dans la description d'une piste (`esds`).
fn aac_config(stsd: &[u8]) -> Option<(u8, u8)> {
    let at = stsd.windows(4).position(|w| w == b"esds")? + 8; // après la version
    // une étiquette et sa longueur (1 à 4 octets, 7 bits chacun) : où commence son contenu
    let tag = |at: usize, want: u8| -> Option<usize> {
        let mut i = at + 1;
        while *stsd.get(i)? & 0x80 != 0 && i < at + 4 {
            i += 1;
        }
        (stsd[at] == want).then_some(i + 1)
    };
    let es = tag(at, 3)?;
    let flags = *stsd.get(es + 2)?;
    if flags & 0xe0 != 0 {
        return None; // des champs en plus, jamais vus ici
    }
    let dec = tag(es + 3, 4)?;
    let cfg = tag(dec + 13, 5)?;
    let (a, b) = (*stsd.get(cfg)?, *stsd.get(cfg + 1)?);
    Some((a >> 3, (b >> 3) & 0x0f))
}

/// Écrit le MP4 d'une piste : ses paquets bout à bout (`data`), leurs tailles et leurs durées, et où le
/// premier commence (`first`), en unités de temps de la piste.
fn save(t: &Track, data: &[u8], sizes: &[u32], deltas: &[u32], first: u64, out: &Path) -> io::Result<()> {
    let dur: u64 = deltas.iter().map(|&d| d as u64).sum();
    let total = first + dur;
    // en-tête : ftyp, puis mdat (les paquets à la suite : un seul morceau), puis moov
    let ftyp = bx(b"ftyp", b"isom\0\0\x02\0isomiso2mp41");
    let data_at = ftyp.len() as u64 + 8;
    let mut mvhd = vec![0u8; 100];
    mvhd[12..16].copy_from_slice(&t.timescale.to_be_bytes());
    mvhd[16..20].copy_from_slice(&(total.min(u32::MAX as u64) as u32).to_be_bytes());
    mvhd[20..24].copy_from_slice(&0x0001_0000u32.to_be_bytes()); // vitesse 1
    mvhd[24..26].copy_from_slice(&0x0100u16.to_be_bytes()); // volume 1
    for (i, v) in [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000].iter().enumerate() {
        mvhd[36 + 4 * i..40 + 4 * i].copy_from_slice(&v.to_be_bytes());
    }
    mvhd[96..100].copy_from_slice(&2u32.to_be_bytes()); // prochain numéro de piste
    let mut tkhd = vec![0u8; 84];
    tkhd[3] = 3; // activée, dans le film
    tkhd[12..16].copy_from_slice(&1u32.to_be_bytes());
    tkhd[20..24].copy_from_slice(&(total.min(u32::MAX as u64) as u32).to_be_bytes());
    tkhd[36..38].copy_from_slice(&0x0100u16.to_be_bytes()); // volume 1
    for (i, v) in [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000].iter().enumerate() {
        tkhd[40 + 4 * i..44 + 4 * i].copy_from_slice(&v.to_be_bytes());
    }
    let mut trak = bx(b"tkhd", &tkhd);
    // un début décalé : segment vide, puis la piste
    if first > 0 {
        let mut elst = vec![0, 0, 0, 0, 0, 0, 0, 2];
        elst.extend_from_slice(&(first.min(u32::MAX as u64) as u32).to_be_bytes());
        elst.extend_from_slice(&(-1i32).to_be_bytes());
        elst.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        elst.extend_from_slice(&(dur.min(u32::MAX as u64) as u32).to_be_bytes());
        elst.extend_from_slice(&0i32.to_be_bytes());
        elst.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        trak.extend(bx(b"edts", &bx(b"elst", &elst)));
    }
    let mut mdhd = vec![0u8; 24];
    mdhd[12..16].copy_from_slice(&t.timescale.to_be_bytes());
    mdhd[16..20].copy_from_slice(&(dur.min(u32::MAX as u64) as u32).to_be_bytes());
    mdhd[20..22].copy_from_slice(&0x55c4u16.to_be_bytes()); // langue « und »
    let mut hdlr = vec![0u8; 8];
    hdlr.extend_from_slice(b"soun");
    hdlr.extend_from_slice(&[0u8; 12]);
    hdlr.extend_from_slice(b"SoundHandler\0");
    // stts : durées regroupées
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for &d in deltas {
        match runs.last_mut() {
            Some((c, v)) if *v == d => *c += 1,
            _ => runs.push((1, d)),
        }
    }
    let mut stts = vec![0, 0, 0, 0];
    stts.extend_from_slice(&(runs.len() as u32).to_be_bytes());
    for (c, d) in runs {
        stts.extend_from_slice(&c.to_be_bytes());
        stts.extend_from_slice(&d.to_be_bytes());
    }
    // morceaux de `PER_CHUNK` paquets (le dernier : le reste), à la suite dans mdat
    let n_chunks = sizes.len().div_ceil(PER_CHUNK);
    let rest = sizes.len() % PER_CHUNK;
    let mut groups = vec![(1u32, PER_CHUNK.min(sizes.len()) as u32)];
    if rest > 0 && n_chunks > 1 {
        groups.push((n_chunks as u32, rest as u32));
    }
    let mut stsc = vec![0, 0, 0, 0];
    stsc.extend_from_slice(&(groups.len() as u32).to_be_bytes());
    for (first, per) in groups {
        stsc.extend_from_slice(&first.to_be_bytes());
        stsc.extend_from_slice(&per.to_be_bytes());
        stsc.extend_from_slice(&1u32.to_be_bytes());
    }
    let mut stsz = vec![0u8; 8];
    stsz.extend_from_slice(&(sizes.len() as u32).to_be_bytes());
    for s in sizes {
        stsz.extend_from_slice(&s.to_be_bytes());
    }
    let big = data_at + data.len() as u64 > u32::MAX as u64;
    let mut starts = Vec::with_capacity(n_chunks);
    let mut at = if big { data_at + 8 } else { data_at };
    for c in sizes.chunks(PER_CHUNK) {
        starts.push(at);
        at += c.iter().map(|&s| s as u64).sum::<u64>();
    }
    let mut c = vec![0, 0, 0, 0];
    c.extend_from_slice(&(starts.len() as u32).to_be_bytes());
    for &o in &starts {
        if big {
            c.extend_from_slice(&o.to_be_bytes());
        } else {
            c.extend_from_slice(&(o as u32).to_be_bytes());
        }
    }
    let chunk = bx(if big { b"co64" } else { b"stco" }, &c);
    let stbl = [t.stsd.clone(), bx(b"stts", &stts), bx(b"stsc", &stsc), bx(b"stsz", &stsz), chunk].concat();
    let dinf = bx(b"dinf", &bx(b"dref", &[&[0u8, 0, 0, 0, 0, 0, 0, 1][..], &bx(b"url ", &[0, 0, 0, 1])].concat()));
    let minf = bx(b"minf", &[bx(b"smhd", &[0u8; 8]), dinf, bx(b"stbl", &stbl)].concat());
    trak.extend(bx(b"mdia", &[bx(b"mdhd", &mdhd), bx(b"hdlr", &hdlr), minf].concat()));
    let moov = bx(b"moov", &[bx(b"mvhd", &mvhd), bx(b"trak", &trak)].concat());
    let mut o = io::BufWriter::new(File::create(out)?);
    o.write_all(&ftyp)?;
    if big {
        o.write_all(&1u32.to_be_bytes())?;
        o.write_all(b"mdat")?;
        o.write_all(&(data.len() as u64 + 16).to_be_bytes())?;
    } else {
        o.write_all(&((data.len() + 8) as u32).to_be_bytes())?;
        o.write_all(b"mdat")?;
    }
    o.write_all(data)?;
    o.write_all(&moov)?;
    o.into_inner().map_err(|e| e.into_error())?.sync_all()
}

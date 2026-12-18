//! Pistes audio d'un MP4 : seule la première (le mélange) reste « activée », comme le fait FFmpeg.
//! OBS active toutes les pistes d'un enregistrement ; avec les pistes séparées, les lecteurs de Windows
//! (Lecteur multimédia, Films et TV, Media Foundation) jouent alors la dernière : le micro seul. Les
//! autres pistes restent dans le fichier, intactes (les logiciels de montage les voient toutes) : seul un
//! bit de leur en-tête change.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

/// Une boîte MP4 dans un bloc : son type, le début de son contenu et sa fin (relatifs au bloc).
struct Boxed {
    kind: [u8; 4],
    body: usize,
    end: usize,
}

/// Les boîtes qui se suivent dans `data` (entre `from` et `to`).
fn boxes(data: &[u8], from: usize, to: usize) -> Vec<Boxed> {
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

/// Désactive les pistes audio après la première, dans le fichier même. Renvoie le nombre de pistes
/// changées (0 : rien à faire, une seule piste ou déjà ainsi).
pub fn first_audio_only(path: &Path) -> std::io::Result<usize> {
    let mut f = File::options().read(true).write(true).open(path)?;
    let len = f.metadata()?.len();
    let mut pos = 0u64;
    let mut changed = 0;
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
        // un « moov » (l'index du fichier) : quelques Mo au plus, même pour une longue vidéo
        if &h[4..8] == b"moov" && size - header <= 256 << 20 {
            let mut moov = vec![0u8; (size - header) as usize];
            f.seek(SeekFrom::Start(pos + header))?;
            f.read_exact(&mut moov)?;
            for (off, v) in patches(&moov) {
                f.seek(SeekFrom::Start(pos + header + off as u64))?;
                f.write_all(&[v])?;
                changed += 1;
            }
        }
        pos += size;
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
}

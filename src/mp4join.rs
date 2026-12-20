//! Ajoute à un MP4 les pistes d'autres MP4. Le MP4 de Windows (Media Foundation) n'accepte qu'une piste
//! audio : à l'export d'une vidéo avec les pistes séparées, le son du PC et le micro sont écrits chacun
//! dans son fichier, puis ajoutés ici au fichier de la vidéo (qui a déjà le mélange).
//!
//! Rien de la vidéo n'est recopié : les données des pistes ajoutées vont au bout du fichier, puis l'index
//! (« moov ») est réécrit à la fin avec les nouvelles pistes. L'ancien index est coupé s'il était au
//! bout, sinon il devient une boîte vide (« free », que les lecteurs sautent).

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

/// Une boîte au premier niveau du fichier : son type, sa position et sa taille (en-tête compris), la
/// taille de son en-tête, et si elle était annoncée « jusqu'à la fin du fichier » (taille 0).
struct Top {
    kind: [u8; 4],
    pos: u64,
    size: u64,
    header: u64,
    to_end: bool,
}

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_string())
}

/// Les boîtes du premier niveau.
fn tops(f: &mut File) -> io::Result<Vec<Top>> {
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
            1 => return Err(bad("truncated box")),
            s => (s, 8),
        };
        if size < header || pos + size > len {
            return Err(bad("box past the end"));
        }
        out.push(Top { kind: [h[4], h[5], h[6], h[7]], pos, size, header, to_end: size32 == 0 });
        pos += size;
    }
    Ok(out)
}

/// Une boîte de l'index, en arbre : celles qui en contiennent d'autres (et qu'on modifie) sont dépliées,
/// les autres gardent leur contenu tel quel.
struct Node {
    kind: [u8; 4],
    data: Vec<u8>,
    kids: Vec<Node>,
}

const CONTAINERS: [&[u8; 4]; 6] = [b"moov", b"trak", b"mdia", b"minf", b"stbl", b"edts"];

fn parse(d: &[u8]) -> io::Result<Vec<Node>> {
    let mut out = Vec::new();
    let mut p = 0usize;
    while p + 8 <= d.len() {
        let size32 = u32::from_be_bytes([d[p], d[p + 1], d[p + 2], d[p + 3]]) as usize;
        let kind = [d[p + 4], d[p + 5], d[p + 6], d[p + 7]];
        let (size, header) = match size32 {
            0 => (d.len() - p, 8),
            1 if p + 16 <= d.len() => (u64::from_be_bytes(d[p + 8..p + 16].try_into().map_err(|_| bad("box"))?) as usize, 16),
            1 => return Err(bad("truncated box")),
            s => (s, 8),
        };
        if size < header || p + size > d.len() {
            return Err(bad("box past the end"));
        }
        let body = &d[p + header..p + size];
        out.push(if CONTAINERS.contains(&&kind) { Node { kind, data: Vec::new(), kids: parse(body)? } } else { Node { kind, data: body.to_vec(), kids: Vec::new() } });
        p += size;
    }
    Ok(out)
}

impl Node {
    fn size(&self) -> u64 {
        let body = if CONTAINERS.contains(&&self.kind) { self.kids.iter().map(Node::size).sum() } else { self.data.len() as u64 };
        body + if body + 8 > u32::MAX as u64 { 16 } else { 8 }
    }

    fn write(&self, out: &mut Vec<u8>) {
        let size = self.size();
        if size > u32::MAX as u64 {
            out.extend_from_slice(&1u32.to_be_bytes());
            out.extend_from_slice(&self.kind);
            out.extend_from_slice(&size.to_be_bytes());
        } else {
            out.extend_from_slice(&(size as u32).to_be_bytes());
            out.extend_from_slice(&self.kind);
        }
        if CONTAINERS.contains(&&self.kind) {
            for k in &self.kids {
                k.write(out);
            }
        } else {
            out.extend_from_slice(&self.data);
        }
    }

    fn child(&self, kind: &[u8; 4]) -> Option<&Node> {
        self.kids.iter().find(|k| &k.kind == kind)
    }

    fn child_mut(&mut self, kind: &[u8; 4]) -> Option<&mut Node> {
        self.kids.iter_mut().find(|k| &k.kind == kind)
    }

    /// La boîte au bout de ce chemin (une suite de types).
    fn at_mut(&mut self, path: &[&[u8; 4]]) -> Option<&mut Node> {
        let mut n = self;
        for k in path {
            n = n.child_mut(k)?;
        }
        Some(n)
    }

    /// Une piste audio ? (mdia > hdlr : version et drapeaux, 4 octets, puis le type)
    fn is_audio(&self) -> bool {
        self.child(b"mdia").and_then(|m| m.child(b"hdlr")).is_some_and(|h| h.data.get(8..12) == Some(b"soun"))
    }
}

fn get(d: &[u8], at: usize, n: usize) -> io::Result<u64> {
    let b = d.get(at..at + n).ok_or_else(|| bad("short box"))?;
    Ok(b.iter().fold(0u64, |acc, &x| (acc << 8) | x as u64))
}

fn put(d: &mut [u8], at: usize, n: usize, v: u64) -> io::Result<()> {
    let b = d.get_mut(at..at + n).ok_or_else(|| bad("short box"))?;
    for (i, x) in b.iter_mut().enumerate() {
        *x = (v >> (8 * (n - 1 - i))) as u8;
    }
    Ok(())
}

/// mvhd : unité de temps, durée (dans cette unité), et où sont-elles (selon la version, 4 ou 8 octets).
fn mvhd_fields(d: &[u8]) -> io::Result<(u32, usize, usize)> {
    let v1 = d.first() == Some(&1);
    let (ts_at, dur_at, dur_n) = if v1 { (20, 24, 8) } else { (12, 16, 4) };
    Ok((get(d, ts_at, 4)? as u32, dur_at, dur_n))
}

/// tkhd : position du numéro de piste, de la durée (et sa taille), du groupe de pistes interchangeables.
fn tkhd_fields(d: &[u8]) -> (usize, usize, usize, usize) {
    if d.first() == Some(&1) {
        (20, 28, 8, 46)
    } else {
        (12, 20, 4, 34)
    }
}

/// Une durée d'une unité de temps vers une autre.
fn rescale(v: u64, from: u32, to: u32) -> u64 {
    (v as u128 * to as u128 / from.max(1) as u128) as u64
}

/// edts > elst : la durée de chaque segment est dans l'unité du film (mvhd), qui change de fichier.
fn rescale_elst(d: &mut [u8], from: u32, to: u32) -> io::Result<()> {
    let v1 = d.first() == Some(&1);
    let n = get(d, 4, 4)? as usize;
    let (step, dn) = if v1 { (20, 8) } else { (12, 4) };
    for i in 0..n {
        let at = 8 + i * step;
        let v = rescale(get(d, at, dn)?, from, to);
        put(d, at, dn, if dn == 4 { v.min(u32::MAX as u64) } else { v })?;
    }
    Ok(())
}

/// Les positions des morceaux de données d'une piste (stbl > stco, ou co64 en 64 bits) suivent leur
/// boîte « mdat » déplacée (`moves` : début et fin d'avant, nouveau début). Au-delà de 4 Go, la table
/// passe en 64 bits.
fn shift_chunks(stbl: &mut Node, moves: &[(u64, u64, u64)]) -> io::Result<()> {
    let Some(i) = stbl.kids.iter().position(|k| &k.kind == b"stco" || &k.kind == b"co64") else { return Ok(()) };
    let wide = &stbl.kids[i].kind == b"co64";
    let d = &stbl.kids[i].data;
    let n = get(d, 4, 4)? as usize;
    let mut offs = Vec::with_capacity(n);
    for j in 0..n {
        let o = if wide { get(d, 8 + 8 * j, 8)? } else { get(d, 8 + 4 * j, 4)? };
        let &(from, _, to) = moves.iter().find(|m| o >= m.0 && o < m.1).ok_or_else(|| bad("chunk outside the data"))?;
        offs.push(o - from + to);
    }
    let wide = wide || offs.iter().any(|&o| o > u32::MAX as u64);
    let mut data = d[..8].to_vec();
    for o in offs {
        if wide {
            data.extend_from_slice(&o.to_be_bytes());
        } else {
            data.extend_from_slice(&(o as u32).to_be_bytes());
        }
    }
    stbl.kids[i] = Node { kind: if wide { *b"co64" } else { *b"stco" }, data, kids: Vec::new() };
    Ok(())
}

/// L'index (« moov ») d'un fichier, en arbre.
fn read_moov(f: &mut File, top: &[Top]) -> io::Result<(usize, Node)> {
    let i = top.iter().rposition(|b| &b.kind == b"moov").ok_or_else(|| bad("no moov"))?;
    let b = &top[i];
    if b.size > 256 << 20 {
        return Err(bad("moov too big"));
    }
    let mut d = vec![0u8; (b.size - b.header) as usize];
    f.seek(SeekFrom::Start(b.pos + b.header))?;
    f.read_exact(&mut d)?;
    Ok((i, Node { kind: *b"moov", data: Vec::new(), kids: parse(&d)? }))
}

/// Recopie une boîte d'un fichier à une position d'un autre (une boîte « jusqu'à la fin » reçoit sa vraie
/// taille : elle ne sera plus la dernière).
fn copy_box(src: &mut File, b: &Top, dst: &mut File, at: u64) -> io::Result<()> {
    src.seek(SeekFrom::Start(b.pos))?;
    dst.seek(SeekFrom::Start(at))?;
    let mut left = b.size;
    let mut buf = vec![0u8; 1 << 20];
    let mut first = true;
    while left > 0 {
        let n = left.min(buf.len() as u64) as usize;
        src.read_exact(&mut buf[..n])?;
        if first && b.to_end {
            let s = u32::try_from(b.size).map_err(|_| bad("box too big"))?;
            buf[..4].copy_from_slice(&s.to_be_bytes());
        }
        first = false;
        dst.write_all(&buf[..n])?;
        left -= n as u64;
    }
    Ok(())
}

/// Ajoute au MP4 `main` toutes les pistes des fichiers `extras`, après les siennes, dans l'ordre. Les
/// pistes audio forment un groupe de pistes interchangeables (une seule est jouée à la fois).
pub fn add_tracks(main: &Path, extras: &[&Path]) -> io::Result<()> {
    if extras.is_empty() {
        return Ok(());
    }
    let mut f = OpenOptions::new().read(true).write(true).open(main)?;
    let top = tops(&mut f)?;
    let (mi, mut moov) = read_moov(&mut f, &top)?;
    // une boîte annoncée « jusqu'à la fin du fichier » ne l'est plus : quelque chose la suit maintenant
    for b in top.iter().filter(|b| b.to_end && &b.kind != b"moov") {
        let s = u32::try_from(b.size).map_err(|_| bad("box too big"))?;
        f.seek(SeekFrom::Start(b.pos))?;
        f.write_all(&s.to_be_bytes())?;
    }
    let mvhd = &moov.child(b"mvhd").ok_or_else(|| bad("no mvhd"))?.data;
    let (ts, dur_at, dur_n) = mvhd_fields(mvhd)?;
    let mut dur = get(mvhd, dur_at, dur_n)?;
    let mut next = 1u32;
    for t in moov.kids.iter_mut().filter(|k| &k.kind == b"trak") {
        let audio = t.is_audio();
        if let Some(h) = t.child_mut(b"tkhd") {
            let (id_at, _, _, grp_at) = tkhd_fields(&h.data);
            next = next.max(get(&h.data, id_at, 4)? as u32 + 1);
            if audio {
                put(&mut h.data, grp_at, 2, 1)?;
            }
        }
    }
    // l'ancien index : coupé s'il est au bout du fichier, sinon devenu une boîte vide
    let len = f.metadata()?.len();
    let old = &top[mi];
    let mut end = if old.pos + old.size == len {
        f.set_len(old.pos)?;
        old.pos
    } else {
        f.seek(SeekFrom::Start(old.pos + 4))?;
        f.write_all(b"free")?;
        len
    };
    let mut new_traks = Vec::new();
    for x in extras {
        let mut e = File::open(x)?;
        let et = tops(&mut e)?;
        let (_, emoov) = read_moov(&mut e, &et)?;
        let (ets, _, _) = mvhd_fields(&emoov.child(b"mvhd").ok_or_else(|| bad("no mvhd"))?.data)?;
        // ses données au bout du fichier
        let mut moves = Vec::new();
        for b in et.iter().filter(|b| &b.kind == b"mdat") {
            copy_box(&mut e, b, &mut f, end)?;
            moves.push((b.pos, b.pos + b.size, end));
            end += b.size;
        }
        for mut t in emoov.kids.into_iter().filter(|k| &k.kind == b"trak") {
            let audio = t.is_audio();
            let h = t.child_mut(b"tkhd").ok_or_else(|| bad("no tkhd"))?;
            let (id_at, tdur_at, tdur_n, grp_at) = tkhd_fields(&h.data);
            put(&mut h.data, id_at, 4, next as u64)?;
            next += 1;
            let d = rescale(get(&h.data, tdur_at, tdur_n)?, ets, ts);
            put(&mut h.data, tdur_at, tdur_n, if tdur_n == 4 { d.min(u32::MAX as u64) } else { d })?;
            dur = dur.max(d);
            if audio {
                put(&mut h.data, grp_at, 2, 1)?;
            }
            if let Some(elst) = t.at_mut(&[b"edts", b"elst"]) {
                rescale_elst(&mut elst.data, ets, ts)?;
            }
            let stbl = t.at_mut(&[b"mdia", b"minf", b"stbl"]).ok_or_else(|| bad("no stbl"))?;
            shift_chunks(stbl, &moves)?;
            new_traks.push(t);
        }
    }
    // les nouvelles pistes après les autres ; la durée du film et le prochain numéro de piste
    let at = moov.kids.iter().rposition(|k| &k.kind == b"trak").map_or(moov.kids.len(), |i| i + 1);
    moov.kids.splice(at..at, new_traks);
    let mvhd = moov.child_mut(b"mvhd").ok_or_else(|| bad("no mvhd"))?;
    put(&mut mvhd.data, dur_at, dur_n, if dur_n == 4 { dur.min(u32::MAX as u64) } else { dur })?;
    let n = mvhd.data.len();
    put(&mut mvhd.data, n.checked_sub(4).ok_or_else(|| bad("short mvhd"))?, 4, next as u64)?;
    let mut out = Vec::new();
    moov.write(&mut out);
    f.seek(SeekFrom::Start(end))?;
    f.write_all(&out)?;
    f.set_len(end + out.len() as u64)?;
    f.sync_all()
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

    /// Une piste : tkhd (version 0 : numéro, durée), mdia > hdlr (son type), minf > stbl > stco.
    fn trak(id: u32, dur: u32, handler: &[u8; 4], chunk: u32, elst: Option<u32>) -> Vec<u8> {
        let mut tkhd = vec![0u8; 84];
        tkhd[12..16].copy_from_slice(&id.to_be_bytes());
        tkhd[20..24].copy_from_slice(&dur.to_be_bytes());
        let mut hdlr = vec![0u8; 8];
        hdlr.extend_from_slice(handler);
        hdlr.extend_from_slice(&[0u8; 12]);
        let mut stco = vec![0, 0, 0, 0, 0, 0, 0, 1];
        stco.extend_from_slice(&chunk.to_be_bytes());
        let mdia = bx(b"mdia", &[bx(b"hdlr", &hdlr), bx(b"minf", &bx(b"stbl", &bx(b"stco", &stco)))].concat());
        let mut body = bx(b"tkhd", &tkhd);
        if let Some(d) = elst {
            let mut e = vec![0, 0, 0, 0, 0, 0, 0, 1];
            e.extend_from_slice(&d.to_be_bytes());
            e.extend_from_slice(&[0, 0, 0, 0, 0, 1, 0, 0]);
            body.extend(bx(b"edts", &bx(b"elst", &e)));
        }
        body.extend(mdia);
        bx(b"trak", &body)
    }

    fn mvhd(ts: u32, dur: u32, next: u32) -> Vec<u8> {
        let mut m = vec![0u8; 100];
        m[12..16].copy_from_slice(&ts.to_be_bytes());
        m[16..20].copy_from_slice(&dur.to_be_bytes());
        m[96..100].copy_from_slice(&next.to_be_bytes());
        bx(b"mvhd", &m)
    }

    #[test]
    fn adds_tracks_after_the_video() {
        let dir = std::env::temp_dir().join(format!("shirokap-join-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // principal : ftyp (16 octets), mdat avec « VVVVAAAA » (vidéo au 24, son au 28), moov
        let ftyp = bx(b"ftyp", b"isom\0\0\0\0");
        let main = [ftyp.clone(), bx(b"mdat", b"VVVVAAAA"), bx(b"moov", &[mvhd(1000, 2000, 3), trak(1, 2000, b"vide", 24, None), trak(2, 2000, b"soun", 28, None)].concat())].concat();
        // ajout : unité 90 000, données « MMMM » au 24
        let extra = [ftyp, bx(b"mdat", b"MMMM"), bx(b"moov", &[mvhd(90000, 171000, 2), trak(1, 171000, b"soun", 24, Some(171000))].concat())].concat();
        let (m, x) = (dir.join("m.mp4"), dir.join("x.mp4"));
        std::fs::write(&m, &main).unwrap();
        std::fs::write(&x, &extra).unwrap();
        add_tracks(&m, &[&x]).unwrap();
        let out = std::fs::read(&m).unwrap();
        let mut f = File::open(&m).unwrap();
        let top = tops(&mut f).unwrap();
        let kinds: Vec<&[u8; 4]> = top.iter().map(|b| &b.kind).collect();
        assert_eq!(kinds, [b"ftyp", b"mdat", b"mdat", b"moov"]);
        let (_, moov) = read_moov(&mut f, &top).unwrap();
        let traks: Vec<&Node> = moov.kids.iter().filter(|k| &k.kind == b"trak").collect();
        assert_eq!(traks.len(), 3);
        let t = traks[2];
        let tkhd = &t.child(b"tkhd").unwrap().data;
        // numéro 3, durée dans l'unité du film (1 900 ms), groupe audio
        assert_eq!((get(tkhd, 12, 4).unwrap(), get(tkhd, 20, 4).unwrap(), get(tkhd, 34, 2).unwrap()), (3, 1900, 1));
        assert_eq!(get(&traks[1].child(b"tkhd").unwrap().data, 34, 2).unwrap(), 1);
        let elst = &t.child(b"edts").unwrap().child(b"elst").unwrap().data;
        assert_eq!(get(elst, 8, 4).unwrap(), 1900);
        // ses données ont suivi
        let stco = &t.child(b"mdia").unwrap().child(b"minf").unwrap().child(b"stbl").unwrap().child(b"stco").unwrap().data;
        let at = get(stco, 8, 4).unwrap() as usize;
        assert_eq!(&out[at..at + 4], b"MMMM");
        let mv = &moov.child(b"mvhd").unwrap().data;
        assert_eq!((get(mv, 16, 4).unwrap(), get(mv, 96, 4).unwrap()), (2000, 4));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

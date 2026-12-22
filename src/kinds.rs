//! Les quatre types de fichiers de la galerie (capture, GIF, vidéo, clip) : comment on les reconnaît, et
//! leurs dossiers. Avec « Un dossier par type » (Paramètres › Fichiers), chacun va dans le sien, dans le
//! dossier des captures : Captures, GIF, Videos, Clips. Les noms ne changent pas avec la langue : les mêmes
//! dossiers servent toujours. Les sous-dossiers par fenêtre ou par mois se font à l'intérieur.
//!
//! Le type d'un fichier vient du fichier même, jamais du dossier où il est : un fichier déplacé à la main
//! reste dans le bon onglet.

use crate::common::{is_gif, is_video, log, thumb_path};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub const CAPTURE: u8 = 1;
pub const GIF: u8 = 2;
pub const VIDEO: u8 = 3;
pub const CLIP: u8 = 4;

const DIRS: [&str; 4] = ["Captures", "GIF", "Videos", "Clips"];

/// Type d'un fichier (onglet de la galerie) : 1 capture (PNG, JPEG), 2 GIF, 3 vidéo (enregistrement),
/// 4 clip (gardé par le replay).
pub fn kind_of(p: &Path) -> u8 {
    if is_gif(p) {
        GIF
    } else if is_clip(p) {
        CLIP
    } else if is_video(p) {
        VIDEO
    } else {
        CAPTURE
    }
}

/// Le nom du dossier d'un type.
pub fn dir_name(kind: u8) -> &'static str {
    DIRS[(kind.clamp(1, 4) - 1) as usize]
}

fn is_dir_name(name: &str) -> bool {
    DIRS.iter().any(|d| d.eq_ignore_ascii_case(name))
}

/// Les dossiers que la galerie lit, chacun avec le nom de sous-dossier qu'elle montre : le dossier des
/// captures, ses sous-dossiers, et ceux des dossiers de type (« Captures\2026-12 » se montre « 2026-12 »).
pub fn folders(root: &Path) -> Vec<(PathBuf, String)> {
    let subs = |d: &Path| -> Vec<(PathBuf, String)> { fs::read_dir(d).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).map(|e| (e.path(), e.file_name().to_string_lossy().to_string())).collect() };
    let mut out = vec![(root.to_path_buf(), String::new())];
    for (dir, name) in subs(root) {
        if is_dir_name(&name) {
            let inside = subs(&dir);
            out.push((dir, String::new()));
            out.extend(inside);
        } else {
            out.push((dir, name));
        }
    }
    out
}

/// Un fichier que la galerie montre déjà (voir `folders`), quelle que soit la façon d'écrire son chemin.
pub fn inside(root: &Path, p: &Path) -> bool {
    let (Ok(root), Ok(p)) = (root.canonicalize(), p.canonicalize()) else { return false };
    let Some(Ok(rel)) = p.parent().map(|d| d.strip_prefix(&root)) else { return false };
    let names: Vec<String> = rel.iter().map(|c| c.to_string_lossy().to_string()).collect();
    names.len() < 2 || (names.len() == 2 && is_dir_name(&names[0]))
}

/// Le dossier d'un type pour un fichier de `parent` : le même sous-dossier, dans le dossier de ce type
/// (« GIF\2026-12 » pour « Videos\2026-12 »). None si `parent` n'est pas dans le dossier des captures.
fn home(root: &Path, parent: &Path, kind: u8) -> Option<PathBuf> {
    let rel = parent.strip_prefix(root).ok()?;
    let mut names = rel.iter().peekable();
    if names.peek().is_some_and(|n| is_dir_name(&n.to_string_lossy())) {
        names.next();
    }
    let mut d = root.join(dir_name(kind));
    d.extend(names);
    Some(d)
}

/// Où écrire un fichier de ce type tiré de `src` (une image ou un GIF tiré d'une vidéo) : dans le dossier de
/// son type s'il y en a (créé au besoin), sinon à côté.
pub fn dir_beside(root: &Path, per_kind: bool, src: &Path, kind: u8) -> PathBuf {
    let parent = src.parent().unwrap_or(root).to_path_buf();
    if !per_kind {
        return parent;
    }
    home(root, &parent, kind).filter(|d| fs::create_dir_all(d).is_ok()).unwrap_or(parent)
}

/// Un nom libre dans `dir` : « nom.ext », puis « nom_2.ext »… (`own`, le fichier lui-même, compte comme libre)
pub fn free(dir: &Path, stem: &str, ext: &str, own: Option<&Path>) -> PathBuf {
    let mut p = dir.join(format!("{stem}.{ext}"));
    let mut n = 2;
    while p.exists() && own != Some(p.as_path()) {
        p = dir.join(format!("{stem}_{n}.{ext}"));
        n += 1;
    }
    p
}

/// Les fichiers que la galerie montre, d'après leur nom (les cachés, « .shirokap-… », s'écrivent encore).
pub fn shown(p: &Path) -> bool {
    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("").to_lowercase();
    matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "mp4" | "m4v" | "mov") && !name.starts_with('.')
}

/// Déplace un fichier et sa miniature (avec la durée notée à côté, pour une vidéo). Rien n'est remplacé :
/// `to` doit être libre.
fn move_with_thumb(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(d) = to.parent() {
        fs::create_dir_all(d)?;
    }
    fs::rename(from, to)?;
    let (a, b) = (thumb_path(from), thumb_path(to));
    for ext in ["jpg", "dur"] {
        // (une vieille miniature restée sous ce nom est remplacée ; sans la sienne, elle sera refaite)
        let _ = fs::remove_file(b.with_extension(ext));
        let _ = fs::rename(a.with_extension(ext), b.with_extension(ext));
    }
    Ok(())
}

/// Le dossier de Shirokap (son nom le dit, comme celui de départ) : ce qui y est déjà peut être rangé sans
/// demander. Un autre dossier (les images de l'utilisateur, le bureau…) peut contenir ses propres fichiers.
pub fn ours(root: &Path) -> bool {
    root.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().contains("shirokap"))
}

/// Range dans le dossier de leur type les fichiers posés directement dans le dossier des captures. Les
/// sous-dossiers ne sont pas touchés, aucun fichier n'est remplacé, et un fichier utilisé ailleurs reste où
/// il est. Renvoie chaque fichier déplacé : avant, après.
pub fn sort(root: &Path) -> Vec<(PathBuf, PathBuf)> {
    let mut out = Vec::new();
    let mut left = 0;
    for p in fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| shown(p) && p.is_file()) {
        let (Some(stem), Some(ext)) = (p.file_stem().and_then(|s| s.to_str()), p.extension().and_then(|s| s.to_str())) else { continue };
        let to = free(&root.join(dir_name(kind_of(&p))), stem, ext, None);
        match move_with_thumb(&p, &to) {
            Ok(()) => out.push((p, to)),
            Err(e) => {
                if left == 0 {
                    log(&format!("sorting by type: {} not moved ({e})", p.display()));
                }
                left += 1;
            }
        }
    }
    if !out.is_empty() || left > 0 {
        log(&format!("sorting by type: {} file(s) moved, {left} left in place", out.len()));
    }
    out
}

/// Passe une vidéo en clip (`clip`), ou un clip en vidéo. Rien n'est réencodé : seule la marque du fichier
/// change, il garde sa date, et va dans le dossier de son nouveau type s'il était dans celui de l'ancien.
/// Renvoie où il est maintenant.
pub fn convert(root: &Path, per_kind: bool, p: &Path, clip: bool) -> Result<PathBuf, String> {
    let e = |e: std::io::Error| e.to_string();
    let date = fs::metadata(p).and_then(|m| m.modified()).map_err(e)?;
    if clip {
        mark_clip(p).map_err(e)?;
    } else {
        unmark_clip(p).map_err(e)?;
    }
    let _ = fs::OpenOptions::new().write(true).open(p).and_then(|f| f.set_modified(date));
    let parent = p.parent().ok_or("no folder")?;
    let first = parent.strip_prefix(root).ok().map(|r| r.iter().next().map(|n| n.to_string_lossy().to_string()));
    let dir = match first {
        // dans un dossier de type
        Some(Some(d)) if is_dir_name(&d) => home(root, parent, if clip { CLIP } else { VIDEO }),
        // directement dans le dossier des captures
        Some(None) if per_kind => home(root, parent, if clip { CLIP } else { VIDEO }),
        // un dossier à lui : il y reste
        _ => None,
    }
    .unwrap_or_else(|| parent.to_path_buf());
    let mut stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    if !clip && old_clip_name(p) {
        stem.truncate(stem.len() - ".clip".len());
    }
    let to = free(&dir, &stem, p.extension().and_then(|x| x.to_str()).unwrap_or("mp4"), Some(p));
    if to != p {
        move_with_thumb(p, &to).map_err(e)?;
    }
    Ok(to)
}

// ---------- la marque d'un clip ----------
/// À la fin du fichier : une boîte MP4 « free » (de l'espace libre, que les lecteurs et les logiciels
/// ignorent) qui contient « shirokap-clip ». Elle suit le fichier partout (renommé, déplacé, copié,
/// synchronisé) sans rien imposer à son nom.
const CLIP_MARK: &[u8; 21] = b"\0\0\0\x15freeshirokap-clip";

fn read_clip_mark(p: &Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = fs::File::open(p) else { return false };
    let mut tail = [0u8; 21];
    f.seek(SeekFrom::End(-(tail.len() as i64))).is_ok() && f.read_exact(&mut tail).is_ok() && &tail == CLIP_MARK
}

type Seen = Option<std::collections::HashMap<PathBuf, (Instant, bool)>>;
static SEEN: std::sync::Mutex<Seen> = std::sync::Mutex::new(None);

/// La marque est-elle là ? Retenue une minute par fichier : la galerie demande à chaque image.
fn has_clip_mark(p: &Path) -> bool {
    let now = Instant::now();
    let Ok(mut g) = SEEN.lock() else { return read_clip_mark(p) };
    let seen = g.get_or_insert_with(Default::default);
    if let Some((at, v)) = seen.get(p) {
        if now.duration_since(*at) < Duration::from_secs(60) {
            return *v;
        }
    }
    let v = read_clip_mark(p);
    if seen.len() > 8192 {
        seen.clear();
    }
    seen.insert(p.to_path_buf(), (now, v));
    v
}

/// La marque vient de changer : à relire.
fn forget_mark(p: &Path) {
    if let Some(seen) = SEEN.lock().ok().as_mut().and_then(|g| g.as_mut()) {
        seen.remove(p);
    }
}

/// Marque une vidéo comme clip (rien si elle l'est déjà).
pub fn mark_clip(p: &Path) -> std::io::Result<()> {
    use std::io::Write;
    if !read_clip_mark(p) {
        fs::OpenOptions::new().append(true).open(p)?.write_all(CLIP_MARK)?;
    }
    forget_mark(p);
    Ok(())
}

/// Enlève la marque : le fichier redevient, à l'octet près, celui d'avant.
fn unmark_clip(p: &Path) -> std::io::Result<()> {
    while read_clip_mark(p) {
        let f = fs::OpenOptions::new().write(true).open(p)?;
        f.set_len(f.metadata()?.len() - CLIP_MARK.len() as u64)?;
    }
    forget_mark(p);
    Ok(())
}

/// Nommé « ….clip.mp4 », comme les clips d'avant la 1.5.2.
fn old_clip_name(p: &Path) -> bool {
    p.file_stem().and_then(|s| s.to_str()).is_some_and(|s| s.to_ascii_lowercase().ends_with(".clip"))
}

/// Une vidéo gardée par le replay, ou passée en clip : marquée à l'intérieur du fichier (voir `CLIP_MARK`),
/// ou nommée comme les clips d'avant la 1.5.2.
pub fn is_clip(p: &Path) -> bool {
    is_video(p) && (old_clip_name(p) || has_clip_mark(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("shirokap-kinds-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn names(root: &Path) -> Vec<String> {
        let mut v: Vec<String> = folders(root)
            .iter()
            .flat_map(|(d, _)| fs::read_dir(d).unwrap().flatten())
            .filter(|e| e.path().is_file())
            .map(|e| e.path().strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"))
            .collect();
        v.sort();
        v
    }

    #[test]
    fn sorted_by_type_without_losing_anything() {
        let r = folder("sort");
        for (n, what) in [("a.png", "1"), ("b.JPG", "2"), ("c.gif", "3"), ("d.mp4", "a long enough recording"), ("e.mp4", "a long enough replay"), ("old.clip.mp4", "5"), ("notes.txt", "6"), (".shirokap-rec-1.mp4", "7")] {
            fs::write(r.join(n), what).unwrap();
        }
        mark_clip(&r.join("e.mp4")).unwrap();
        // un nom déjà pris dans le dossier du type, un sous-dossier à l'utilisateur
        fs::create_dir_all(r.join("Captures")).unwrap();
        fs::write(r.join("Captures/a.png"), "other").unwrap();
        fs::create_dir_all(r.join("2026-11")).unwrap();
        fs::write(r.join("2026-11/x.png"), "x").unwrap();
        let moved = sort(&r);
        assert_eq!(moved.len(), 6);
        assert_eq!(names(&r), [".shirokap-rec-1.mp4", "2026-11/x.png", "Captures/a.png", "Captures/a_2.png", "Captures/b.JPG", "Clips/e.mp4", "Clips/old.clip.mp4", "GIF/c.gif", "Videos/d.mp4", "notes.txt"]);
        assert_eq!(fs::read_to_string(r.join("Captures/a.png")).unwrap(), "other");
        assert_eq!(fs::read_to_string(r.join("Captures/a_2.png")).unwrap(), "1");
        // une deuxième fois : plus rien à ranger
        assert!(sort(&r).is_empty());
        let _ = fs::remove_dir_all(&r);
    }

    #[test]
    fn video_to_clip_and_back() {
        let r = folder("convert");
        fs::create_dir_all(r.join("Videos/2026-12")).unwrap();
        let v = r.join("Videos/2026-12/v.mp4");
        fs::write(&v, "some video with enough bytes").unwrap();
        let date = std::time::SystemTime::now() - Duration::from_secs(86_400);
        fs::OpenOptions::new().write(true).open(&v).unwrap().set_modified(date).unwrap();
        assert_eq!(kind_of(&v), VIDEO);
        let c = convert(&r, true, &v, true).unwrap();
        assert_eq!((c.as_path(), kind_of(&c)), (r.join("Clips/2026-12/v.mp4").as_path(), CLIP));
        let b = convert(&r, true, &c, false).unwrap();
        assert_eq!((b.as_path(), kind_of(&b)), (v.as_path(), VIDEO));
        // le même fichier, à la même date
        assert_eq!(fs::read_to_string(&b).unwrap(), "some video with enough bytes");
        let got = fs::metadata(&b).unwrap().modified().unwrap();
        assert!(got.duration_since(date).unwrap_or_else(|e| e.duration()) < Duration::from_secs(1));
        // un clip d'avant la 1.5.2 perd son « .clip » ; hors des dossiers de type, un fichier reste où il est
        fs::create_dir_all(r.join("Mes jeux")).unwrap();
        fs::write(r.join("Mes jeux/a.clip.mp4"), "old").unwrap();
        let a = convert(&r, true, &r.join("Mes jeux/a.clip.mp4"), false).unwrap();
        assert_eq!((a.as_path(), kind_of(&a)), (r.join("Mes jeux/a.mp4").as_path(), VIDEO));
        // dans le dossier des captures même : seulement si l'on range par type
        fs::write(r.join("z.mp4"), "in the main folder").unwrap();
        let z = convert(&r, false, &r.join("z.mp4"), true).unwrap();
        assert_eq!((z.as_path(), kind_of(&z)), (r.join("z.mp4").as_path(), CLIP));
        assert_eq!(convert(&r, true, &z, false).unwrap(), r.join("Videos/z.mp4"));
        let _ = fs::remove_dir_all(&r);
    }

    #[test]
    fn where_things_go() {
        let r = folder("home");
        assert_eq!(home(&r, &r.join("Videos/2026-12"), GIF), Some(r.join("GIF/2026-12")));
        assert_eq!(home(&r, &r, CAPTURE), Some(r.join("Captures")));
        assert_eq!(home(&r, &r.join("2026-11"), GIF), Some(r.join("GIF/2026-11")));
        assert_eq!(home(&r, Path::new("elsewhere"), GIF), None);
        assert_eq!(dir_beside(&r, false, &r.join("Videos/v.mp4"), GIF), r.join("Videos"));
        assert_eq!(dir_beside(&r, true, &r.join("Videos/v.mp4"), GIF), r.join("GIF"));
        fs::create_dir_all(r.join("Clips/a/b")).unwrap();
        fs::create_dir_all(r.join("a/b")).unwrap();
        for (p, yes) in [("x.png", true), ("Clips/x.png", true), ("Clips/a/x.png", true), ("Clips/a/b/x.png", false), ("a/x.png", true), ("a/b/x.png", false)] {
            fs::write(r.join(p), "x").unwrap();
            assert_eq!(inside(&r, &r.join(p)), yes, "{p}");
        }
        assert!(ours(Path::new("Images/Shirokap")) && !ours(Path::new("Images")));
        let _ = fs::remove_dir_all(&r);
    }
}

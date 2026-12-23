//! Désinstallation : ce que Shirokap garde sur le PC, en trois parties (réglages, fichiers de travail, moteur
//! vidéo), et leur suppression.
//! - version installée : le désinstallateur ouvre la fenêtre `gallery::uninstall_win`, qui répond par un code
//!   de sortie, arrête Shirokap, puis relance l'exe avec `--uninstall-clean` pour supprimer ce qui a été coché ;
//! - version portable : la même fenêtre, ouverte depuis les paramètres, fait tout elle-même (`remove_portable`).
//!
//! Seuls les fichiers connus de Shirokap sont supprimés, un par un, jamais un dossier « en entier » : un
//! fichier que quelqu'un aurait rangé là reste. Les captures ne sont jamais touchées.
use crate::common::{config_path, data_local_dir, forget_autostart, self_exe, Config};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// Les parties, à additionner.
pub const SETTINGS: u32 = 1;
pub const WORK: u32 = 2;
pub const ENGINE: u32 = 4;

/// Codes de sortie de la fenêtre, lus par l'installateur (installer/Shirokap.iss) : annulé, ou `GO` + les
/// parties à supprimer. Tout autre code veut dire qu'elle n'a pas pu s'ouvrir.
pub const CANCEL: i32 = 2;
pub const GO: i32 = 64;

const SETTINGS_FILES: [&str; 4] = ["config.toml", "favorites.txt", "last_region.txt", "ui_state.toml"];
const WORK_FILES: [&str; 12] = [
    "thumbs",
    "logs",
    "admin_notice",
    "gallery_cmd.txt",
    "gif_cmd",
    "hotkeys_taken.txt",
    "palette_recent.txt",
    "popup_cmd.txt",
    "preview.pid",
    "reopen_settings",
    "toast.pid",
    "video-state.txt",
];
const ENGINE_FILES: [&str; 2] = ["video-encoders.txt", "video-test.mp4"];

/// Le dossier des réglages et celui des données.
struct Dirs {
    config: PathBuf,
    data: PathBuf,
}

fn dirs() -> Dirs {
    Dirs { config: config_path().parent().map(Path::to_path_buf).unwrap_or_default(), data: data_local_dir() }
}

/// À quelle partie appartient ce fichier du dossier des réglages (`data` faux) ou des données ? Rien : il
/// n'est pas à Shirokap.
fn part_of(data: bool, name: &str) -> Option<u32> {
    // fichier provisoire resté là : « config.toml.1234.tmp », « popup_cmd.tmp »
    let is = |list: &[&str]| list.iter().any(|f| *f == name || name.strip_suffix(".tmp").is_some_and(|n| n.strip_prefix(f).is_some_and(|r| r.starts_with('.')) || f.strip_suffix(".txt") == Some(n)));
    if !data {
        is(&SETTINGS_FILES).then_some(SETTINGS)
    } else if name.starts_with("obs-") || is(&ENGINE_FILES) {
        Some(ENGINE)
    } else {
        is(&WORK_FILES).then_some(WORK)
    }
}

/// Les fichiers et dossiers présents des parties demandées. `keep` (le dossier des captures) n'est jamais
/// supprimé, ni un dossier qui le contient.
fn targets(d: &Dirs, mask: u32, keep: &Path) -> Vec<PathBuf> {
    let low = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let keep = low(keep);
    let mut out = Vec::new();
    for (dir, data) in [(&d.config, false), (&d.data, true)] {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let wanted = part_of(data, &e.file_name().to_string_lossy()).is_some_and(|p| p & mask != 0);
            if wanted && (keep.as_os_str().is_empty() || !keep.starts_with(low(&e.path()))) {
                out.push(e.path());
            }
        }
    }
    out
}

/// Place prise sur le disque. Un lien vers un autre dossier compte pour rien (il ne sera pas suivi).
fn weight(p: &Path) -> u64 {
    match fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => fs::read_dir(p).into_iter().flatten().flatten().map(|e| weight(&e.path())).sum(),
        Ok(m) if m.is_file() => m.len(),
        _ => 0,
    }
}

/// Place prise par une partie, ou rien si elle n'est pas là.
pub fn size(part: u32) -> Option<u64> {
    let t = targets(&dirs(), part, Path::new(&Config::load().save_dir));
    (!t.is_empty()).then(|| t.iter().map(|p| weight(p)).sum())
}

/// Supprime les parties demandées. Un fichier encore pris (le moteur vidéo met un instant à s'arrêter) est
/// réessayé, `patience` au plus en tout. Renvoie faux s'il en reste.
fn clean_in(d: &Dirs, mask: u32, keep: &Path, patience: Duration) -> bool {
    let end = Instant::now() + patience;
    let mut done = true;
    for p in targets(d, mask, keep) {
        loop {
            let dir = fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir());
            let ok = if dir { fs::remove_dir_all(&p) } else { fs::remove_file(&p) }.is_ok();
            if ok || fs::symlink_metadata(&p).is_err() {
                break;
            }
            if Instant::now() >= end {
                done = false;
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    // les dossiers, seulement s'ils sont vides
    for dir in [&d.config, &d.data] {
        if fs::remove_dir(dir).is_ok() {
            if let Some(up) = dir.parent() {
                let _ = fs::remove_dir(up);
            }
        }
    }
    done
}

/// `--uninstall-clean <parties>` : lancé par le désinstallateur une fois Shirokap arrêté.
pub fn clean(mask: u32) -> bool {
    let keep = Config::load().save_dir;
    clean_in(&dirs(), mask, Path::new(&keep), Duration::from_secs(10))
}

/// Le désinstallateur posé à côté de l'exe par l'installateur, ou rien : version portable.
fn uninstaller() -> Option<PathBuf> {
    let dir = self_exe()?.parent()?.to_path_buf();
    fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| {
        let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        name.starts_with("unins") && name.ends_with(".exe")
    })
}

/// Ouvre la fenêtre de désinstallation depuis l'appli.
pub fn open() {
    crate::common::allow_foreground();
    let done = match (uninstaller(), self_exe()) {
        (Some(u), _) => std::process::Command::new(u).args(["/SILENT", "/MENU"]).spawn(),
        (None, Some(me)) => std::process::Command::new(me).arg("--uninstall-portable").spawn(),
        _ => return,
    };
    if let Err(e) = done {
        crate::common::log(&format!("the uninstall window could not start: {e}"));
    }
}

/// Ferme Shirokap comme avec « Quitter » (un enregistrement en cours est gardé) et attend qu'il soit parti,
/// 30 s au plus. Bloquant.
pub fn close_app() {
    if !crate::daemon::is_running() {
        return;
    }
    crate::common::send_to_daemon("quit");
    let end = Instant::now() + Duration::from_secs(30);
    while crate::daemon::is_running() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Termine ce programme sur-le-champ avec ce code, de n'importe quel fil : la fenêtre n'a plus rien à écrire,
/// et sans événement (souris immobile) elle pouvait rester ouverte.
pub fn end(code: i32) -> ! {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
    unsafe { TerminateProcess(GetCurrentProcess(), code as u32) };
    std::process::exit(code)
}

/// Ce qui n'a pas pu être enlevé.
#[derive(Default)]
pub struct Left {
    pub files: bool,
    pub task: bool,
    pub exe: bool,
}

/// Version portable, une fois Shirokap fermé : son démarrage avec Windows, ce qui a été coché, puis l'exe
/// lui-même, mis à la corbeille. Bloquant (Windows peut demander une confirmation).
pub fn remove_portable(mask: u32) -> Left {
    let task = !forget_autostart();
    let files = mask != 0 && !clean(mask);
    Left { files, task, exe: self_exe().is_none_or(|p| trash::delete(&p).is_err()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un faux profil : réglages, données, un fichier inconnu dans chaque dossier.
    fn fake(name: &str) -> (PathBuf, Dirs) {
        let root = std::env::temp_dir().join(format!("shirokap-uninstall-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let d = Dirs { config: root.join("Roaming/Shirokap/config"), data: root.join("Local/Shirokap/data") };
        for f in ["config.toml", "config.toml.42.tmp", "favorites.txt", "ui_state.toml"] {
            write(&d.config.join(f));
        }
        for f in ["thumbs/a.jpg", "logs/shirokap.log", "popup_cmd.txt", "popup_cmd.tmp", "obs-32.1.0/bin/obs.dll", "obs-config/x/y.json", "obs-32.1.0.zip.part", "video-encoders.txt"] {
            write(&d.data.join(f));
        }
        (root, d)
    }
    fn write(p: &Path) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, b"0123456789").unwrap();
    }
    fn left(root: &Path) -> Vec<String> {
        fn walk(p: &Path, root: &Path, out: &mut Vec<String>) {
            for e in fs::read_dir(p).into_iter().flatten().flatten() {
                if e.path().is_dir() {
                    walk(&e.path(), root, out);
                } else {
                    out.push(e.path().strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
                }
            }
        }
        let mut out = Vec::new();
        walk(root, root, &mut out);
        out.sort();
        out
    }
    const NO_WAIT: Duration = Duration::ZERO;

    #[test]
    fn nothing_ticked_removes_nothing() {
        let (root, d) = fake("none");
        let before = left(&root);
        assert!(clean_in(&d, 0, Path::new(""), NO_WAIT));
        assert_eq!(left(&root), before);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn each_part_alone() {
        for (part, roaming, thumbs, engine) in [(SETTINGS, false, true, true), (WORK, true, false, true), (ENGINE, true, true, false)] {
            let (root, d) = fake(&format!("part{part}"));
            assert!(clean_in(&d, part, Path::new(""), NO_WAIT));
            let l = left(&root).join(" ");
            assert_eq!((l.contains("Roaming"), l.contains("thumbs"), l.contains("obs-")), (roaming, thumbs, engine), "{l}");
            assert_eq!((l.contains("popup_cmd"), l.contains("video-encoders")), (thumbs, engine), "{l}");
            let _ = fs::remove_dir_all(root);
        }
    }

    #[test]
    fn everything_leaves_no_folder() {
        let (root, d) = fake("all");
        assert!(clean_in(&d, SETTINGS | WORK | ENGINE, Path::new("C:/Users/x/Pictures/Shirokap"), NO_WAIT));
        assert!(!root.join("Roaming/Shirokap").exists() && !root.join("Local/Shirokap").exists());
        assert!(root.join("Roaming").exists() && root.join("Local").exists()); // ceux de Windows restent
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn unknown_files_and_captures_stay() {
        let (root, d) = fake("keep");
        write(&d.config.join("mes notes.txt"));
        write(&d.data.join("config.toml.vieux")); // pas à nous dans ce dossier
        write(&d.data.join("logs/Captures/photo.png")); // captures rangées dans un de nos dossiers
        assert!(clean_in(&d, SETTINGS | WORK | ENGINE, &d.data.join("LOGS/captures"), NO_WAIT));
        let l = left(&root);
        assert_eq!(l, ["Local/Shirokap/data/config.toml.vieux", "Local/Shirokap/data/logs/Captures/photo.png", "Local/Shirokap/data/logs/shirokap.log", "Roaming/Shirokap/config/mes notes.txt"]);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn weight_of_a_part() {
        let (root, d) = fake("weight");
        let w = |m| targets(&d, m, Path::new("")).iter().map(|p| weight(p)).sum::<u64>();
        assert_eq!((w(SETTINGS), w(WORK), w(ENGINE)), (40, 40, 40));
        let _ = fs::remove_dir_all(root);
    }
}

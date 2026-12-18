//! Moteur vidéo (OBS) : rien n'est installé tant qu'on n'active pas la vidéo. À l'activation, le fichier
//! officiel d'OBS est téléchargé une seule fois depuis les releases d'OBS, vérifié par son empreinte
//! SHA-256 (écrite ici, donc dans l'exe signé), puis seules les parties utiles sont gardées (environ
//! 55 Mo : moteur, capture, encodeurs, son ; pas l'interface d'OBS) dans le dossier de données de
//! Shirokap. Une copie de shirokap.exe est posée à côté (`shirokap-video.exe`) : OBS cherche ses
//! fichiers (et son programme d'écriture des vidéos) à côté de l'exécutable qui l'utilise. C'est cette
//! copie qui enregistre ; le tray et la galerie ne chargent jamais OBS.
//!
//! Les fichiers ajoutés depuis (filtre anti-bruit du micro, licence d'OBS) sont récupérés seuls pour un
//! moteur déjà installé : quelques centaines de Ko lus directement dans le même fichier officiel
//! (requêtes partielles), chacun vérifié par son empreinte SHA-256 écrite ici.

use crate::common::*;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering},
};

/// Version d'OBS utilisée (celle attendue par les liaisons Rust libobs-rs du projet).
pub const OBS_VERSION: &str = "32.1.0";
/// Fichier officiel (Windows 64 bits) et son empreinte SHA-256.
const OBS_URL: &str = "https://github.com/obsproject/obs-studio/releases/download/32.1.0/OBS-Studio-32.1.0-Windows-x64.zip";
const OBS_SHA256: &str = "7c742f250dc1355ca4a7ccfbcd07a1b63f53ea46f4e052bce2426d8d324ee90d";
pub const OBS_SIZE: u64 = 184_819_056;
/// Modules d'OBS gardés : capture (écran, fenêtre, jeu), écriture des fichiers (MP4 d'OBS et FFmpeg),
/// encodeurs AMD (dans obs-ffmpeg), NVIDIA, Intel, processeur, son.
const PLUGINS: [&str; 7] = ["win-capture", "obs-outputs", "obs-ffmpeg", "obs-nvenc", "obs-qsv11", "obs-x264", "win-wasapi"];
/// Fichiers du programme d'OBS laissés de côté : son interface, ses scripts.
const BIN_SKIP: [&str; 6] = ["Qt6", "obs64", "lua51", "obs-scripting", "obs-frontend-api", "datachannel"];

/// Dossier du moteur installé.
pub fn runtime_dir() -> PathBuf {
    data_local_dir().join(format!("obs-{OBS_VERSION}"))
}

/// La copie de Shirokap qui enregistre, à côté d'OBS.
pub fn recorder_exe() -> PathBuf {
    runtime_dir().join("shirokap-video.exe")
}

/// Le moteur est-il installé en entier ?
pub fn installed() -> bool {
    runtime_dir().join(".complete").exists()
}

/// Taille du moteur installé (octets).
pub fn installed_size() -> u64 {
    fn walk(p: &Path) -> u64 {
        fs::read_dir(p)
            .map(|d| {
                d.flatten()
                    .map(|e| match e.metadata() {
                        Ok(m) if m.is_dir() => walk(&e.path()),
                        Ok(m) => m.len(),
                        Err(_) => 0,
                    })
                    .sum()
            })
            .unwrap_or(0)
    }
    walk(&runtime_dir())
}

/// Met (ou remet) à côté d'OBS une copie identique de l'exe en cours ; refaite après chaque mise à
/// jour de Shirokap.
pub fn ensure_recorder() -> Result<PathBuf, String> {
    let src = self_exe().ok_or("exe path unknown")?;
    let dst = recorder_exe();
    let same = match (fs::read(&src), fs::read(&dst)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if !same {
        fs::copy(&src, &dst).map_err(|e| format!("copy of the recorder failed: {e}"))?;
    }
    Ok(dst)
}

/// Avancement de l'installation, partagé avec l'interface.
#[derive(Default)]
pub struct Progress {
    pub done: AtomicU64,  // octets téléchargés, puis fichiers installés
    pub total: AtomicU64, // octets à télécharger, puis fichiers à installer
    pub stage: AtomicU8,  // 0 téléchargement, 1 installation
    pub cancel: AtomicBool,
}

impl Progress {
    /// Avancement de l'étape en cours, de 0 à 1.
    pub fn frac(&self) -> f32 {
        let t = self.total.load(Ordering::Acquire);
        if t == 0 {
            0.0
        } else {
            (self.done.load(Ordering::Acquire) as f64 / t as f64).min(1.0) as f32
        }
    }
}

/// Télécharge, vérifie et installe le moteur. Long (plusieurs minutes selon la connexion) : à lancer
/// dans un fil à part.
pub fn install(p: &Progress) -> Result<(), String> {
    let dir = runtime_dir();
    let base = dir.parent().ok_or("no data folder")?.to_path_buf();
    fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    let zip = base.join(format!("obs-{OBS_VERSION}.zip.part"));
    let r = (|| {
        let hash = download(OBS_URL, &zip, p)?;
        if hash != OBS_SHA256 {
            return Err(format!("checksum mismatch: {hash}"));
        }
        // extraction dans un dossier à part, renommé seulement une fois complet
        let tmp = base.join(format!("obs-{OBS_VERSION}.tmp"));
        let _ = fs::remove_dir_all(&tmp);
        if let Err(e) = extract(&zip, &tmp, p) {
            let _ = fs::remove_dir_all(&tmp);
            return Err(e);
        }
        let _ = fs::remove_dir_all(&dir);
        fs::rename(&tmp, &dir).map_err(|e| format!("rename: {e}"))?;
        fs::write(dir.join(".complete"), OBS_VERSION).map_err(|e| e.to_string())?;
        ensure_recorder()?;
        Ok(())
    })();
    let _ = fs::remove_file(&zip);
    if let Err(e) = &r {
        log(&format!("video engine: install failed: {e}"));
    } else {
        log(&format!("video engine: OBS {OBS_VERSION} installed in {}", dir.display()));
    }
    r
}

/// Un fichier du zip officiel ajouté au moteur après la 1.5.0 : où il est dans le zip (pour le lire
/// seul), et son empreinte une fois décompressé.
pub struct Extra {
    name: &'static str,
    offset: u64, // en-tête local dans le zip
    packed: u64, // taille compressée (deflate)
    sha256: &'static str,
}

/// Le filtre anti-bruit du micro (obs-filters, avec son texte anglais) et la licence d'OBS.
const EXTRAS: [Extra; 3] = [
    Extra {
        name: "obs-plugins/64bit/obs-filters.dll",
        offset: 172_547_293,
        packed: 186_059,
        sha256: "ed4cf1da5ccdc8f4e04eda5d18a9a81dfc7bdd33aa14eef3967a69e8c59edfd6",
    },
    Extra {
        name: "data/obs-plugins/obs-filters/locale/en-US.ini",
        offset: 49_111_248,
        packed: 1_490,
        sha256: "c7a48d517977ee95a334b7ffe94dd6d20e70fedd58687f2c4d5ece52a573f82d",
    },
    Extra {
        name: "data/obs-studio/license/gplv2.txt",
        offset: 54_261_214,
        packed: 5_365,
        sha256: "78ce5d7501f02474332840dc892748c304033a94d23356ba7a95a939dc38f7b2",
    },
];

/// Licence d'OBS (GPL-2.0), posée avec le moteur.
pub fn license_file() -> PathBuf {
    runtime_dir().join("data").join("obs-studio").join("license").join("gplv2.txt")
}

/// Le filtre anti-bruit du micro est-il là ?
pub fn has_noise_filter() -> bool {
    runtime_dir().join("obs-plugins").join("64bit").join("obs-filters.dll").exists()
}

/// Complète un moteur installé par une version précédente : récupère seulement les fichiers ajoutés
/// depuis (quelques centaines de Ko), vérifiés un par un. Sans connexion, tout le reste marche quand
/// même ; on réessaiera au prochain démarrage.
pub fn complete() {
    if !installed() {
        return;
    }
    for e in EXTRAS.iter() {
        let out = runtime_dir().join(e.name.replace('/', "\\"));
        if out.exists() {
            continue;
        }
        match fetch_extra(e) {
            Ok(data) => {
                let tmp = out.with_extension("part");
                let ok = out.parent().map(fs::create_dir_all).transpose().is_ok() && fs::write(&tmp, &data).is_ok() && fs::rename(&tmp, &out).is_ok();
                if ok {
                    log(&format!("video engine: added {}", e.name));
                } else {
                    let _ = fs::remove_file(&tmp);
                    log(&format!("video engine: could not write {}", out.display()));
                }
            }
            Err(x) => {
                log(&format!("video engine: could not fetch {}: {x}", e.name));
                return; // pas de connexion : inutile d'essayer les autres
            }
        }
    }
}

/// Lit un seul fichier dans le zip officiel : son en-tête local, puis ses données, décompressées et
/// vérifiées par leur empreinte.
fn fetch_extra(e: &Extra) -> Result<Vec<u8>, String> {
    // en-tête local (30 octets) + nom + champ extra : 30 + 512 suffit largement
    let raw = http_get(OBS_URL, Some((e.offset, 30 + 512 + e.packed)), None)?;
    if raw.len() < 30 || raw[..4] != [0x50, 0x4b, 0x03, 0x04] {
        return Err("not a zip entry".into());
    }
    let nl = u16::from_le_bytes([raw[26], raw[27]]) as usize;
    let el = u16::from_le_bytes([raw[28], raw[29]]) as usize;
    let start = 30 + nl + el;
    let end = start + e.packed as usize;
    if &raw[30..30 + nl] != e.name.as_bytes() || raw.len() < end {
        return Err("unexpected zip entry".into());
    }
    let mut data = Vec::new();
    std::io::Read::read_to_end(&mut flate2::read::DeflateDecoder::new(&raw[start..end]), &mut data).map_err(|x| format!("inflate: {x}"))?;
    let hash = format!("{:x}", Sha256::digest(&data));
    if hash != e.sha256 {
        return Err(format!("checksum mismatch: {hash}"));
    }
    Ok(data)
}

/// Vidéo du test d'enregistrement (une seule, remplacée à chaque test).
pub fn test_file() -> PathBuf {
    data_local_dir().join("video-test.mp4")
}

/// Enlève le moteur (place libérée sur le disque), et la vidéo du test.
pub fn uninstall() -> Result<(), String> {
    let _ = fs::remove_file(test_file());
    fs::remove_dir_all(runtime_dir()).map_err(|e| e.to_string())
}

/// Enlève le moteur dès que l'enregistreur s'est arrêté (le tray l'arrête quand la vidéo est coupée) :
/// sa copie de Shirokap d'abord (verrouillée tant qu'il tourne), puis le reste.
pub fn uninstall_wait() -> Result<(), String> {
    let exe = recorder_exe();
    for i in 0..50 {
        if !exe.exists() || fs::remove_file(&exe).is_ok() {
            break;
        }
        if i == 49 {
            return Err("the video engine is still running".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    let _ = fs::remove_file(runtime_dir().join(".complete"));
    uninstall()
}

/// Où va un fichier du zip officiel dans le moteur installé (rien : on ne le garde pas). Le programme
/// d'OBS (bin/64bit) est mis à plat à la racine, à côté de la copie de Shirokap.
fn target(name: &str) -> Option<String> {
    if name.ends_with('/') || name.ends_with(".pdb") {
        return None;
    }
    let p: Vec<&str> = name.split('/').collect();
    match p.as_slice() {
        ["bin", "64bit", f] if !BIN_SKIP.iter().any(|s| f.starts_with(s)) => Some(f.to_string()),
        ["data", "libobs", ..] => Some(name.to_string()),
        ["data", "obs-plugins", m, ..] if PLUGINS.contains(m) => Some(name.to_string()),
        ["obs-plugins", "64bit", f] if PLUGINS.iter().any(|m| f.strip_suffix(".dll") == Some(m)) => Some(name.to_string()),
        // depuis la 1.5.1 : le filtre anti-bruit (sans les effets vidéo de ce module) et la licence d'OBS
        _ if EXTRAS.iter().any(|e| e.name == name) => Some(name.to_string()),
        _ => None,
    }
}

fn extract(zip: &Path, dir: &Path, p: &Progress) -> Result<(), String> {
    let file = fs::File::open(zip).map_err(|e| e.to_string())?;
    let mut ar = zip::ZipArchive::new(std::io::BufReader::new(file)).map_err(|e| format!("zip: {e}"))?;
    let todo = ar.file_names().filter(|n| target(n).is_some()).count();
    p.done.store(0, Ordering::Release);
    p.total.store(todo as u64, Ordering::Release);
    p.stage.store(1, Ordering::Release);
    for i in 0..ar.len() {
        if p.cancel.load(Ordering::Acquire) {
            return Err("cancelled".into());
        }
        let mut f = ar.by_index(i).map_err(|e| format!("zip: {e}"))?;
        // un nom de fichier qui sortirait du dossier est ignoré
        if f.enclosed_name().is_none() {
            continue;
        }
        let Some(rel) = target(f.name()) else { continue };
        let out = dir.join(rel.replace('/', "\\"));
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut w = fs::File::create(&out).map_err(|e| format!("{}: {e}", out.display()))?;
        std::io::copy(&mut f, &mut w).map_err(|e| format!("{}: {e}", out.display()))?;
        p.done.fetch_add(1, Ordering::AcqRel);
    }
    Ok(())
}

/// Télécharge `url` dans `dest` (HTTPS, par le système, redirections suivies) ; renvoie l'empreinte
/// SHA-256 du fichier.
fn download(url: &str, dest: &Path, p: &Progress) -> Result<String, String> {
    p.total.store(OBS_SIZE, Ordering::Release);
    p.done.store(0, Ordering::Release);
    let mut out = std::io::BufWriter::new(fs::File::create(dest).map_err(|e| e.to_string())?);
    let mut hash = Sha256::new();
    http_get(
        url,
        None,
        Some(&mut |chunk: &[u8]| {
            if p.cancel.load(Ordering::Acquire) {
                return Err("cancelled".into());
            }
            hash.update(chunk);
            out.write_all(chunk).map_err(|e| e.to_string())?;
            p.done.fetch_add(chunk.len() as u64, Ordering::AcqRel);
            Ok(())
        }),
    )?;
    out.flush().map_err(|e| e.to_string())?;
    Ok(format!("{:x}", hash.finalize()))
}

/// Reçoit chaque morceau lu ; une erreur arrête la lecture.
type Sink<'a> = &'a mut dyn FnMut(&[u8]) -> Result<(), String>;

/// Lit `url` (HTTPS, par le système, redirections suivies), en entier ou seulement `range` (début,
/// longueur). Avec `sink`, chaque morceau lui est donné au fil de l'eau ; sinon le tout est renvoyé.
fn http_get(url: &str, range: Option<(u64, u64)>, mut sink: Option<Sink>) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Networking::WinHttp::*;
    let rest = url.strip_prefix("https://").ok_or("https only")?;
    let (host, path) = rest.split_once('/').map(|(h, q)| (h, format!("/{q}"))).ok_or("bad url")?;
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (agent, host_w, path_w, get) = (w(&format!("Shirokap/{}", env!("CARGO_PKG_VERSION"))), w(host), w(&path), w("GET"));
    struct H(*mut core::ffi::c_void);
    impl Drop for H {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { WinHttpCloseHandle(self.0) };
            }
        }
    }
    let err = |what: &str| format!("{what} failed ({})", std::io::Error::last_os_error());
    unsafe {
        let session = H(WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, std::ptr::null(), std::ptr::null(), 0));
        if session.0.is_null() {
            return Err(err("WinHttpOpen"));
        }
        if range.is_some() {
            // petites lectures faites en arrière-plan : sans connexion, on abandonne vite
            WinHttpSetTimeouts(session.0, 5000, 5000, 10000, 10000);
        }
        let conn = H(WinHttpConnect(session.0, host_w.as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0));
        if conn.0.is_null() {
            return Err(err("WinHttpConnect"));
        }
        let req = H(WinHttpOpenRequest(conn.0, get.as_ptr(), path_w.as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null(), WINHTTP_FLAG_SECURE));
        if req.0.is_null() {
            return Err(err("WinHttpOpenRequest"));
        }
        // une partie seulement : en-tête Range (gardé par WinHTTP en suivant les redirections)
        let header = range.map(|(a, n)| w(&format!("Range: bytes={a}-{}", a + n - 1)));
        let (hp, hl) = header.as_ref().map(|h| (h.as_ptr(), (h.len() - 1) as u32)).unwrap_or((std::ptr::null(), 0));
        if WinHttpSendRequest(req.0, hp, hl, std::ptr::null(), 0, 0, 0) == 0 || WinHttpReceiveResponse(req.0, std::ptr::null_mut()) == 0 {
            return Err(err("download"));
        }
        let mut status = 0u32;
        let mut len = 4u32;
        WinHttpQueryHeaders(req.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, std::ptr::null(), &mut status as *mut u32 as *mut _, &mut len, std::ptr::null_mut());
        if status != if range.is_some() { 206 } else { 200 } {
            return Err(format!("HTTP {status}"));
        }
        let mut all = Vec::new();
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            let mut n = 0u32;
            if WinHttpReadData(req.0, buf.as_mut_ptr() as *mut _, buf.len() as u32, &mut n) == 0 {
                return Err(err("read"));
            }
            if n == 0 {
                break;
            }
            let chunk = &buf[..n as usize];
            match sink.as_mut() {
                Some(f) => f(chunk)?,
                None => all.extend_from_slice(chunk),
            }
        }
        Ok(all)
    }
}

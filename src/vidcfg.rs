//! Réglages vidéo traduits en valeurs pour OBS (presets Léger / Standard / Qualité / Personnalisé),
//! estimation du poids, et petits fichiers partagés entre le tray, l'enregistreur et la galerie :
//! état en cours (replay, enregistrement) et encodeurs disponibles sur ce PC. Rien ici ne charge OBS.

use crate::common::*;
use std::{
    fs,
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// Ce que l'enregistreur demande à OBS.
#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    /// hauteur de l'image (0 : celle de l'écran) ; jamais plus grande que l'écran
    pub height: u32,
    pub fps: u32,
    /// "h264" | "hevc" | "av1"
    pub codec: String,
    /// "auto" | "nvenc" | "amf" | "qsv" | "x264"
    pub encoder: String,
    /// qualité constante (CQP / CRF) : 18 très net, 23 net, 28 léger
    pub cq: u32,
}

/// Netteté « Haute » : le minimum des presets, et celle de départ du personnalisé.
pub const SHARP: u32 = 19;

/// Les presets : nom de config, nom affiché, hauteur, images/s, qualité. Ils se distinguent par la taille et
/// les images par seconde ; la netteté est toujours au moins haute.
pub const PRESETS: [(&str, &str, u32, u32, u32); 3] =
    [("light", "Léger", 720, 30, SHARP), ("standard", "Standard", 720, 60, SHARP), ("quality", "Qualité", 1080, 60, 18)];

pub fn params(c: &Config) -> Params {
    match PRESETS.iter().find(|p| p.0 == c.video_preset) {
        Some(&(_, _, height, fps, cq)) => Params { height, fps, codec: "h264".into(), encoder: "auto".into(), cq },
        None => {
            // x264 ne fait que du H.264
            let codec = if c.video_encoder == "x264" { "h264".to_string() } else { c.video_codec.clone() };
            Params { height: c.video_height, fps: c.video_fps.clamp(10, 240), codec, encoder: c.video_encoder.clone(), cq: c.video_cq.clamp(10, 40) }
        }
    }
}

/// Taille de l'image enregistrée pour un écran de `base` pixels : hauteur demandée (sans agrandir),
/// mêmes proportions, dimensions paires (exigées par les encodeurs).
pub fn out_size(p: &Params, base: (u32, u32)) -> (u32, u32) {
    let (w, h) = (base.0.max(2), base.1.max(2));
    let oh = if p.height == 0 { h } else { p.height.min(h) };
    let ow = (w as u64 * oh as u64 / h as u64) as u32;
    (ow & !1, oh & !1)
}

/// Tout ce qui demande de relancer l'enregistreur quand ça change (le reste est relu à chaque fichier).
pub fn signature(c: &Config) -> String {
    let p = params(c);
    format!(
        "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        p.height, p.fps, p.codec, p.encoder, p.cq, c.video_monitor, c.video_cursor, c.video_game, c.video_stretch, c.video_tracks, c.video_buffer_secs, c.video_buffer_mb, c.video_buffer_reset
    )
}

/// Famille d'un encodeur d'OBS, d'après son identifiant.
pub fn family(id: &str) -> &'static str {
    let id = id.to_ascii_lowercase();
    if id.contains("nvenc") {
        "nvenc"
    } else if id.contains("amf") {
        "amf"
    } else if id.contains("qsv") {
        "qsv"
    } else if id == "obs_x264" {
        "x264"
    } else {
        "other"
    }
}

/// Nom lisible d'une famille d'encodeurs.
pub fn family_name(f: &str) -> &'static str {
    match f {
        "nvenc" => "NVIDIA NVENC",
        "amf" => "AMD AMF",
        "qsv" => "Intel Quick Sync",
        "x264" => "x264",
        _ => "?",
    }
}

// ---------- encodeurs disponibles ----------
fn caps_path() -> PathBuf {
    data_local_dir().join("video-encoders.txt")
}

/// Encodeurs vidéo trouvés par OBS sur ce PC (famille, codec), notés à chaque démarrage de
/// l'enregistreur : la galerie s'en sert pour griser ce qui n'existe pas ici.
pub fn caps() -> Vec<(String, String)> {
    fs::read_to_string(caps_path())
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once(' ').map(|(a, b)| (a.to_string(), b.to_string())))
        .collect()
}

pub fn save_caps(list: &[(String, String)]) {
    let txt: Vec<String> = list.iter().map(|(f, c)| format!("{f} {c}")).collect();
    let _ = fs::write(caps_path(), txt.join("\n"));
}

// ---------- état en cours ----------
fn state_path() -> PathBuf {
    data_local_dir().join("video-state.txt")
}

/// Ce que fait l'enregistreur en ce moment, écrit par le tray (menu moderne, galerie).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    /// le replay garde les dernières secondes en mémoire
    pub buffer: bool,
    /// début de l'enregistrement en cours
    pub rec_since: Option<SystemTime>,
}

pub fn state() -> State {
    let txt = fs::read_to_string(state_path()).unwrap_or_default();
    let mut st = State::default();
    let mut words = txt.split_whitespace();
    while let Some(w) = words.next() {
        match w {
            "buffer" => st.buffer = true,
            "rec" => st.rec_since = words.next().and_then(|t| t.parse::<u64>().ok()).map(|ms| UNIX_EPOCH + Duration::from_millis(ms)),
            _ => {}
        }
    }
    st
}

pub fn set_state(st: State) {
    if st == State::default() {
        let _ = fs::remove_file(state_path());
        return;
    }
    let mut parts = Vec::new();
    if st.buffer {
        parts.push("buffer".to_string());
    }
    if let Some(t) = st.rec_since {
        parts.push(format!("rec {}", t.duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)));
    }
    crate::common::write_shared(&state_path(), &parts.join(" "));
}

/// « 1:05 », « 12:30 », « 1:02:03 ».
/// Durée d'une vidéo, comme l'affiche Windows : les secondes entamées ne comptent pas (2:00 pour 120,8 s).
/// (Un cheveu sous la seconde compte : 119,99 s, c'est 2:00.)
pub fn length(secs: f64) -> String {
    clock((secs.max(0.0) + 0.02).floor() as u64)
}

pub fn clock(secs: u64) -> String {
    if secs >= 3600 {
        format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
    } else {
        format!("{}:{:02}", secs / 60, secs % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_always_sharp() {
        for p in PRESETS {
            let c = Config { video_preset: p.0.into(), ..Default::default() };
            assert!(params(&c).cq <= SHARP, "{}", p.0);
        }
        assert!(params(&Config { video_preset: "custom".into(), ..Default::default() }).cq <= SHARP);
    }

    #[test]
    fn sizes() {
        let p = Params { height: 1080, fps: 60, codec: "h264".into(), encoder: "auto".into(), cq: 23 };
        assert_eq!(out_size(&p, (2560, 1440)), (1920, 1080));
        assert_eq!(out_size(&p, (1280, 720)), (1280, 720)); // pas d'agrandissement
        assert_eq!(out_size(&p, (3440, 1440)), (2580, 1080));
        let n = Params { height: 0, ..p.clone() };
        assert_eq!(out_size(&n, (1366, 768)), (1366, 768));
        assert_eq!(clock(65), "1:05");
        assert_eq!((length(120.9), length(119.99), length(119.5), length(0.0)), ("2:00".into(), "2:00".into(), "1:59".into(), "0:00".into()));
        assert_eq!(clock(3723), "1:02:03");
    }
}

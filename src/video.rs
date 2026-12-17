//! Enregistrement vidéo avec OBS (moteur téléchargé à part, voir `obsrt`). Ce code ne tourne que dans
//! la copie `shirokap-video.exe` posée à côté d'OBS : le tray et la galerie ne chargent jamais OBS
//! (obs.dll n'est chargé qu'au premier appel, voir build.rs).

use crate::common::*;
use libobs_simple::output::simple::ObsContextSimpleExt;
use libobs_simple::sources::windows::MonitorCaptureSourceBuilder;
use libobs_wrapper::{
    data::{output::ObsOutputTrait, video::ObsVideoInfoBuilder},
    enums::ObsLogLevel,
    logger::ObsLogger,
    sources::ObsSourceBuilder,
    utils::{ObsPath, StartupInfo},
};
use std::{fs, io::Write, time::Duration};

/// Messages d'OBS : tous dans obs.log (pour comprendre un souci), les erreurs aussi dans le journal de
/// Shirokap.
#[derive(Debug)]
struct Logger;

impl ObsLogger for Logger {
    fn log(&mut self, level: ObsLogLevel, msg: String) {
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(log_dir().join("obs.log")) {
            let _ = writeln!(f, "[{level}] {msg}");
        }
        if matches!(level, ObsLogLevel::Error) {
            log(&format!("OBS: {msg}"));
        }
    }
}

/// Test du moteur : `secs` secondes de l'écran principal dans `path` (MP4). Quitte avec le code 0 si
/// le fichier est écrit, 2 sinon (la raison est dans le journal).
pub fn run_test(path: String, secs: u64) {
    // OBS n'est chargé qu'au premier appel : sans lui à côté de l'exe, on s'arrête avant
    if !self_exe().and_then(|e| Some(e.parent()?.join("obs.dll"))).is_some_and(|p| p.exists()) {
        log("video test: OBS is not next to this exe");
        std::process::exit(3);
    }
    match record_test(&path, secs) {
        Ok(size) => {
            log(&format!("video test ok: {path} ({size} bytes)"));
            std::process::exit(0);
        }
        Err(e) => {
            log(&format!("video test failed: {e}"));
            std::process::exit(2);
        }
    }
}

fn record_test(path: &str, secs: u64) -> Result<u64, String> {
    let _ = fs::create_dir_all(log_dir());
    let _ = fs::remove_file(log_dir().join("obs.log"));
    let monitors = MonitorCaptureSourceBuilder::get_monitors().map_err(|e| format!("monitors: {e:?}"))?;
    let mon = monitors.iter().find(|m| m.is_primary).or(monitors.first()).ok_or("no monitor")?.clone();
    // 1080p au plus, en gardant les proportions de l'écran (dimensions paires pour l'encodeur)
    let (w, h) = (mon.width.max(2), mon.height.max(2));
    let k = (1920.0 / w as f64).min(1080.0 / h as f64).min(1.0);
    let (ow, oh) = (((w as f64 * k) as u32) & !1, ((h as f64 * k) as u32) & !1);
    let video = ObsVideoInfoBuilder::new().fps_num(60).fps_den(1).base_width(w).base_height(h).output_width(ow).output_height(oh).build();
    let cfg_dir = data_local_dir().join("obs-config"); // réglages que les modules d'OBS gardent
    let _ = fs::create_dir_all(&cfg_dir);
    let mut ctx = StartupInfo::new()
        .set_video_info(video)
        .set_module_config_path(ObsPath::new(&cfg_dir.to_string_lossy()))
        .set_logger(Box::new(Logger))
        .start()
        .map_err(|e| format!("OBS start: {e:?}"))?;
    let mut scene = ctx.scene("main", Some(0)).map_err(|e| format!("scene: {e:?}"))?;
    let _screen = ctx
        .source_builder::<MonitorCaptureSourceBuilder, _>("screen")
        .map_err(|e| format!("source: {e:?}"))?
        .set_monitor(&mon)
        .add_to_scene(&mut scene)
        .map_err(|e| format!("source: {e:?}"))?;
    // encodeur de la carte graphique s'il y en a un (NVIDIA, AMD, Intel), sinon le processeur
    let mut output = ctx.simple_output_builder("test", ObsPath::new(path)).video_bitrate(12_000).build_managed().map_err(|e| format!("output: {e:?}"))?;
    output.start().map_err(|e| format!("start: {e:?}"))?;
    let encoder = output.report().video_encoder_plugin_id.clone();
    log(&format!("video test: recording with {encoder} ({ow}x{oh}, 60 fps)"));
    let _ = fs::write(log_dir().join("video-test.txt"), &encoder);
    std::thread::sleep(Duration::from_secs(secs));
    output.output().stop().map_err(|e| format!("stop: {e:?}"))?;
    // le fichier est fermé un instant après l'arrêt
    for _ in 0..50 {
        std::thread::sleep(Duration::from_millis(100));
        if fs::metadata(path).is_ok_and(|m| m.len() > 0) {
            break;
        }
    }
    let size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    if size == 0 {
        return Err("empty file".into());
    }
    Ok(size)
}

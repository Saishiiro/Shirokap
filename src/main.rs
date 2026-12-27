// Shirokap - lightweight screenshot tool for Windows
// Copyright (C) 2026 Saishiiro
//
// This program is free software: you can redistribute it and/or modify it under the terms of the
// GNU General Public License as published by the Free Software Foundation, version 3.
// This program is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY;
// without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.
// See the LICENSE file for details. Additional terms under section 7 of the license
// (author attribution, origin, name and logo) apply: see the NOTICE.md file.

#![windows_subsystem = "windows"] // pas de fenêtre de console

mod annot;
mod audiodev;
mod av1hdr;
mod capture;
mod common;
mod daemon;
mod editor;
mod gif;
mod montage;
mod mixdown;
mod mp4audio;
mod mp4join;
mod mp4tracks;
mod nv12;
mod gifplay;
mod mediaedit;
mod gallery;
mod i18n;
mod icons;
mod i18n_table;
mod import;
mod keydlg;
mod kinds;
mod obsrt;
mod ocr;
mod overlay;
mod picker;
mod pin;
mod pointer;
mod preview;
mod region;
mod motion;
mod stretch;
mod toast;
mod trayui;
mod uninstall;
mod vaudio;
mod vdec;
mod vexport;
mod vidcfg;
mod vidctl;
mod video;
mod vsound;
mod watched;
mod zoom;

fn main() {
    common::dpi_aware(); // indispensable pour capturer en vraie résolution (4K) avec la mise à l'échelle Windows
    let a: Vec<String> = std::env::args().collect();
    let arg = |i: usize| a.get(i + 1).cloned().unwrap_or_default();
    // le désinstallateur supprime ce qui a été coché : avant tout le reste, pour ne rien recréer (journal…)
    if let Some(i) = a.iter().position(|x| x == "--uninstall-clean") {
        std::process::exit(if uninstall::clean(arg(i).parse().unwrap_or(0)) { 0 } else { 1 });
    }
    let region_pos = a.iter().position(|x| x == "--region" || x == "--region-clip" || x == "--region-text" || x == "--region-gif");
    let gif_pos = a.iter().position(|x| x == "--gif");
    let pin_pos = a.iter().position(|x| x == "--pin");
    let gui = a.iter().any(|x| x == "--gui");
    let portable = a.iter().any(|x| x == "--uninstall-portable");
    let leave = portable || a.iter().any(|x| x == "--uninstall");
    let menu_pos = a.iter().position(|x| x == "--menu");
    let hotkey_pos = a.iter().position(|x| x == "--hotkey");
    let preview_pos = a.iter().position(|x| x == "--preview");
    let video_pos = a.iter().position(|x| x == "--video-test");
    let recorder = a.iter().any(|x| x == "--recorder");
    let toast_pos = a.iter().position(|x| x == "--toast");
    let mode = if menu_pos.is_some() {
        "menu"
    } else if hotkey_pos.is_some() {
        "hotkey"
    } else if region_pos.is_some() {
        "region"
    } else if pin_pos.is_some() {
        "pin"
    } else if gif_pos.is_some() {
        "gif"
    } else if preview_pos.is_some() {
        "preview"
    } else if video_pos.is_some() {
        "video"
    } else if recorder {
        "recorder"
    } else if toast_pos.is_some() {
        "toast"
    } else if leave {
        "uninstall"
    } else if gui {
        "gallery"
    } else {
        "daemon"
    };
    common::install_panic_hook(mode); // les plantages sont écrits dans le journal
    i18n::set_lang(&common::Config::load().language); // langue de l'interface
    if mode == "daemon" {
        common::log(&format!("daemon started (v{})", env!("CARGO_PKG_VERSION")));
    }
    if let Some(i) = menu_pos {
        let n = |k: usize| a.get(i + k).and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
        trayui::run(n(1), n(2), n(3) == 1, n(4) == 1); // menu moderne du tray
    } else if let Some(i) = hotkey_pos {
        gallery::run_hotkey(arg(i).parse().unwrap_or(0)); // changer un raccourci depuis le tray
    } else if let Some(i) = region_pos {
        let kind = match a[i].as_str() {
            "--region-clip" => region::Kind::Clip,
            "--region-text" => region::Kind::Text,
            "--region-gif" => region::Kind::Gif,
            _ => region::Kind::Save,
        };
        let app = a.get(i + 2).filter(|s| !s.starts_with("--")).cloned().unwrap_or_default();
        region::run(arg(i), kind, app); // overlay de capture de zone (capture, presse-papiers ou texte)
    } else if let Some(i) = pin_pos {
        pin::run(arg(i)); // capture épinglée à l'écran
    } else if let Some(i) = gif_pos {
        gif::run(arg(i), a.get(i + 2).cloned().unwrap_or_default(), a.get(i + 3).cloned().unwrap_or_default()); // enregistrement GIF
    } else if let Some(i) = preview_pos {
        preview::run(arg(i)); // aperçu flottant après une capture
    } else if let Some(i) = toast_pos {
        toast::run(arg(i), arg(i + 1), arg(i + 2)); // notification discrète (vidéo)
    } else if recorder {
        video::run_recorder(a.clone()); // replay et enregistrement (copie posée à côté d'OBS, lancée par le tray)
    } else if let Some(i) = video_pos {
        video::run_test(arg(i), 10); // test du moteur vidéo (lancé par la copie posée à côté d'OBS)
    } else if leave {
        std::process::exit(gallery::run_uninstall(portable)); // version installée : le désinstallateur lit sa réponse
    } else if gui {
        let edit = a.iter().position(|x| x == "--edit").map(arg);
        // paramètres ouverts sur la page Système ou Vidéo
        let page = if a.iter().any(|x| x == "--system") { "system" } else if a.iter().any(|x| x == "--video") { "video" } else { "" };
        gallery::run(a.iter().any(|x| x == "--settings"), edit, page, a.iter().any(|x| x == "--centered")); // galerie + paramètres (ou éditeur)
    } else {
        daemon::run(); // démon : tray + raccourcis + capture
    }
}

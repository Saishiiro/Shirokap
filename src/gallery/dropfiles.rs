//! Fichiers glissés sur la fenêtre quand Shirokap tourne en administrateur.
//!
//! Windows sépare les programmes administrateurs des autres : l'Explorateur, qui n'en est pas un, ne peut pas
//! parler à la cible de dépôt habituelle (OLE) de la fenêtre, et le curseur montre « interdit ». L'ancienne
//! façon de déposer (le message WM_DROPFILES) passe, elle, si la fenêtre l'autorise et n'a plus de cible
//! OLE. Seule différence à l'usage : la fenêtre ne sait pas que des fichiers la survolent, seulement qu'ils
//! sont déposés.
use crate::common::{is_elevated, log};
use eframe::egui;
use std::{
    path::PathBuf,
    sync::{Mutex, OnceLock},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    UI::{
        Shell::{DefSubclassProc, DragAcceptFiles, DragFinish, DragQueryFileW, RemoveWindowSubclass, SetWindowSubclass, HDROP},
        WindowsAndMessaging::{ChangeWindowMessageFilterEx, MSGFLT_ALLOW, WM_COPYDATA, WM_DROPFILES, WM_NCDESTROY},
    },
};

/// Message interne de Windows qui porte la liste des fichiers d'un programme à l'autre.
const WM_COPYGLOBALDATA: u32 = 0x0049;
const ID: usize = 0x5348_4B50;

static DROPPED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static WAKE: OnceLock<egui::Context> = OnceLock::new();

/// À la création de la fenêtre, dans son fil. Rien à faire sans droits administrateur : la fenêtre a déjà sa
/// cible de dépôt.
pub(super) fn accept(hwnd: isize, ctx: &egui::Context) {
    if hwnd == 0 || !is_elevated() {
        return;
    }
    let _ = WAKE.set(ctx.clone());
    let h = hwnd as HWND;
    unsafe {
        let _ = windows::Win32::System::Ole::RevokeDragDrop(windows::Win32::Foundation::HWND(h));
        let mut ok = SetWindowSubclass(h, Some(on_message), ID, 0) != 0;
        for m in [WM_DROPFILES, WM_COPYDATA, WM_COPYGLOBALDATA] {
            ok &= ChangeWindowMessageFilterEx(h, m, MSGFLT_ALLOW, std::ptr::null_mut()) != 0;
        }
        DragAcceptFiles(h, 1);
        log(if ok { "administrator rights: files can be dropped on the gallery (legacy drop)" } else { "administrator rights: dropping files on the gallery could not be allowed" });
    }
}

/// Les fichiers déposés depuis la dernière fois.
pub(super) fn take() -> Vec<PathBuf> {
    DROPPED.lock().map(|mut d| std::mem::take(&mut *d)).unwrap_or_default()
}

unsafe extern "system" fn on_message(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _id: usize, _data: usize) -> LRESULT {
    match msg {
        WM_DROPFILES => {
            let drop = w as HDROP;
            let n = DragQueryFileW(drop, u32::MAX, std::ptr::null_mut(), 0);
            let mut files = Vec::new();
            for i in 0..n {
                let len = DragQueryFileW(drop, i, std::ptr::null_mut(), 0) as usize;
                let mut name = vec![0u16; len + 1];
                let got = DragQueryFileW(drop, i, name.as_mut_ptr(), name.len() as u32) as usize;
                name.truncate(got);
                if got > 0 {
                    files.push(PathBuf::from(<std::ffi::OsString as std::os::windows::ffi::OsStringExt>::from_wide(&name)));
                }
            }
            DragFinish(drop);
            if let Ok(mut d) = DROPPED.lock() {
                d.append(&mut files);
            }
            if let Some(ctx) = WAKE.get() {
                ctx.request_repaint();
            }
            0
        }
        WM_NCDESTROY => {
            RemoveWindowSubclass(h, Some(on_message), ID);
            DefSubclassProc(h, msg, w, l)
        }
        _ => DefSubclassProc(h, msg, w, l),
    }
}

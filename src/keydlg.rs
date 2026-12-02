//! Fenêtre « Raccourci » façon Windows, pour le menu du tray en style « Système » : une simple fenêtre
//! Win32 (texte, champ, boutons) dans un fil du démon, sans moteur graphique, donc presque rien en
//! mémoire. Même fonctionnement que la fenêtre moderne (gallery/keywin.rs) : on écrit la touche ou on
//! clique sur « Enregistrer » puis on l'appuie (lecture directe du clavier, comme dans les paramètres).
use crate::common::*;
use crate::gallery::form::normalize_hotkey;
use crate::gallery::hotkeys::{poll_hotkey, Poll};
use crate::gallery::keywin::{hotkey_of, HOTKEYS};
use crate::gallery::ui_kit::lone_typing_key;
use crate::i18n::*;
use std::cell::RefCell;
use windows_sys::Win32::{
    Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{CreateFontW, DeleteObject, GetSysColorBrush, InvalidateRect, SetBkMode, SetTextColor, COLOR_WINDOW, HDC, HFONT, TRANSPARENT},
    System::LibraryLoader::GetModuleHandleW,
    UI::HiDpi::GetDpiForSystem,
    UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus},
    UI::WindowsAndMessaging::*,
};

const ID_EDIT: usize = 100;
const ID_REC: usize = 101;
const ID_CLEAR: usize = 102;
const ID_MSG: usize = 103;
const ID_DESC: usize = 104;
const ID_OK: usize = 1;
const ID_CANCEL: usize = 2;
const TIMER: usize = 1;

struct State {
    idx: usize,
    cfg: Config,
    edit: HWND,
    rec_btn: HWND,
    ok: HWND,
    msg: HWND,
    recording: bool,
    msg_color: COLORREF,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn text_of(h: HWND) -> String {
    let mut buf = [0u16; 256];
    let n = unsafe { GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn set_text(h: HWND, s: &str) {
    let t = w(s);
    unsafe {
        SetWindowTextW(h, t.as_ptr());
    }
}

/// Couleur COLORREF (0x00BBGGRR).
fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}

/// Vérifie le champ : message sous le champ et bouton « Valider » actif ou non.
fn validate(st: &mut State) {
    let val = normalize_hotkey(&text_of(st.edit));
    let valid = val.is_empty() || val.parse::<global_hotkey::hotkey::HotKey>().is_ok();
    let taken = (0..HOTKEYS.len()).filter(|&i| i != st.idx).find(|&i| {
        let other = hotkey_of(&mut st.cfg, i).clone();
        !val.is_empty() && normalize_hotkey(&other).eq_ignore_ascii_case(&val)
    });
    let (msg, color) = if !valid {
        (tr("Touche non reconnue. Exemples : F7, Pause, Ctrl+Shift+S, Alt+F12.").to_string(), rgb(200, 40, 40))
    } else if let Some(i) = taken {
        (trf("Déjà utilisé par « {0} ».", &[&tr(HOTKEYS[i].0)]), rgb(170, 100, 0))
    } else if hotkey_taken_elsewhere(&val) {
        (tr("Déjà pris par un autre programme : ce raccourci ne fonctionnera pas. Choisis-en un autre.").to_string(), rgb(170, 100, 0))
    } else if lone_typing_key(&val) {
        (tr("Touche seule : elle ne pourra plus être tapée dans les autres applications.").to_string(), rgb(170, 100, 0))
    } else if val.is_empty() {
        (tr("Champ vide : le raccourci sera désactivé.").to_string(), rgb(90, 90, 90))
    } else {
        (String::new(), rgb(90, 90, 90))
    };
    st.msg_color = color;
    set_text(st.msg, &msg);
    unsafe {
        EnableWindow(st.ok, (valid && taken.is_none()) as i32);
        InvalidateRect(st.msg, std::ptr::null(), 1);
    }
}

fn start_recording(hwnd: HWND, st: &mut State) {
    st.recording = true;
    set_text(st.rec_btn, tr("Annuler"));
    st.msg_color = rgb(0, 90, 180);
    set_text(st.msg, &format!("{}  ·  {}", tr("Appuie sur les touches…"), tr("Échap : annuler · Retour arrière : vider")));
    unsafe {
        EnableWindow(st.edit, 0);
        EnableWindow(st.ok, 0);
        SetTimer(hwnd, TIMER, 30, None);
    }
}

fn stop_recording(hwnd: HWND, st: &mut State, value: Option<String>) {
    st.recording = false;
    if let Some(v) = value {
        set_text(st.edit, &v);
    }
    set_text(st.rec_btn, tr("Enregistrer|raccourci"));
    unsafe {
        KillTimer(hwnd, TIMER);
        EnableWindow(st.edit, 1);
    }
    validate(st);
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = wp & 0xFFFF;
            let code = (wp >> 16) as u32 & 0xFFFF;
            STATE.with(|s| {
                // pas d'emprunt en double : changer le texte du champ renvoie aussitôt un WM_COMMAND
                // (EN_CHANGE) à cette fonction, qu'on ignore alors (on revérifie le champ juste après)
                let Ok(mut s) = s.try_borrow_mut() else { return };
                let Some(st) = s.as_mut() else { return };
                match id {
                    ID_REC if code == BN_CLICKED => {
                        if st.recording {
                            stop_recording(hwnd, st, None);
                        } else {
                            start_recording(hwnd, st);
                        }
                    }
                    ID_CLEAR if code == BN_CLICKED => {
                        if st.recording {
                            stop_recording(hwnd, st, None);
                        }
                        set_text(st.edit, "");
                        validate(st);
                    }
                    ID_EDIT if code == EN_CHANGE && !st.recording => validate(st),
                    ID_OK => {
                        if !st.recording {
                            // on repart de la config sur le disque (elle a pu changer depuis l'ouverture)
                            let mut c = Config::load();
                            *hotkey_of(&mut c, st.idx) = normalize_hotkey(&text_of(st.edit));
                            c.save();
                            DestroyWindow(hwnd);
                        }
                    }
                    ID_CANCEL => {
                        if st.recording {
                            stop_recording(hwnd, st, None);
                        } else {
                            DestroyWindow(hwnd);
                        }
                    }
                    _ => {}
                }
            });
            0
        }
        WM_TIMER => {
            STATE.with(|s| {
                // pas d'emprunt en double : changer le texte du champ renvoie aussitôt un WM_COMMAND
                // (EN_CHANGE) à cette fonction, qu'on ignore alors (on revérifie le champ juste après)
                let Ok(mut s) = s.try_borrow_mut() else { return };
                let Some(st) = s.as_mut() else { return };
                if !st.recording {
                    return;
                }
                match poll_hotkey() {
                    Poll::Wait => {}
                    Poll::Cancel => stop_recording(hwnd, st, None),
                    Poll::Clear => stop_recording(hwnd, st, Some(String::new())),
                    Poll::Combo(c) => stop_recording(hwnd, st, Some(c)),
                }
            });
            0
        }
        WM_CTLCOLORSTATIC => {
            // textes sur le fond de la fenêtre ; le message sous le champ dans sa couleur
            let dc = wp as HDC;
            let color = STATE.with(|s| s.try_borrow().ok().and_then(|s| s.as_ref().filter(|st| st.msg == lp as HWND).map(|st| st.msg_color)));
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, color.unwrap_or(rgb(30, 30, 30)));
            GetSysColorBrush(COLOR_WINDOW) as LRESULT
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// Ouvre la fenêtre pour le raccourci `idx` et attend qu'elle se ferme. À lancer dans un fil à part :
/// elle a sa propre boucle de messages. Si on valide, la config est enregistrée (le démon la recharge).
pub fn run(idx: usize) {
    let idx = idx.min(HOTKEYS.len() - 1);
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let class = w("ShirokapHotkey");
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: inst,
            hIcon: LoadIconW(inst, 1 as _), // icône de l'exe
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            hbrBackground: GetSysColorBrush(COLOR_WINDOW),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class.as_ptr(),
        };
        RegisterClassW(&wc); // déjà enregistrée au deuxième appel : sans importance

        let dpi = GetDpiForSystem().max(96) as i32;
        let s = |v: i32| v * dpi / 96;
        let style = WS_CAPTION | WS_SYSMENU;
        let mut r = RECT { left: 0, top: 0, right: s(460), bottom: s(176) };
        AdjustWindowRectEx(&mut r, style, 0, 0);
        let (ww, wh) = (r.right - r.left, r.bottom - r.top);
        let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let title = w(&format!("Shirokap · {}", tr(HOTKEYS[idx].0)));
        let hwnd = CreateWindowExW(0, class.as_ptr(), title.as_ptr(), style, (sw - ww) / 2, (sh - wh) / 2, ww, wh, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
        if hwnd.is_null() {
            return;
        }
        let font: HFONT = CreateFontW(-(9 * dpi / 72), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, w("Segoe UI").as_ptr());
        let child = |cls: &str, text: &str, style: u32, ex: u32, x: i32, y: i32, cw: i32, ch: i32, id: usize| -> HWND {
            let h = CreateWindowExW(ex, w(cls).as_ptr(), w(text).as_ptr(), WS_CHILD | WS_VISIBLE | style, s(x), s(y), s(cw), s(ch), hwnd, id as _, inst, std::ptr::null());
            SendMessageW(h, WM_SETFONT, font as WPARAM, 1);
            h
        };
        child("STATIC", tr("Une touche seule (F7, Pause…) ou une combinaison (Ctrl, Alt, Shift ou Win + une touche)."), 0, 0, 16, 14, 428, 34, ID_DESC);
        let mut cfg = Config::load();
        let current = hotkey_of(&mut cfg, idx).clone();
        let edit = child("EDIT", &current, WS_TABSTOP | ES_AUTOHSCROLL as u32, WS_EX_CLIENTEDGE, 16, 56, 226, 26, ID_EDIT);
        let rec_btn = child("BUTTON", tr("Enregistrer|raccourci"), WS_TABSTOP, 0, 250, 55, 98, 28, ID_REC);
        child("BUTTON", tr("Désactiver"), WS_TABSTOP, 0, 354, 55, 90, 28, ID_CLEAR);
        let msg = child("STATIC", "", 0, 0, 16, 90, 428, 34, ID_MSG);
        child("BUTTON", tr("Annuler"), WS_TABSTOP, 0, 262, 134, 88, 28, ID_CANCEL);
        let ok = child("BUTTON", tr("Valider"), WS_TABSTOP | BS_DEFPUSHBUTTON as u32, 0, 356, 134, 88, 28, ID_OK);

        let mut st = State { idx, cfg, edit, rec_btn, ok, msg, recording: false, msg_color: rgb(90, 90, 90) };
        // on a cliqué pour changer ce raccourci : on écoute tout de suite les touches
        start_recording(hwnd, &mut st);
        STATE.with(|s| *s.borrow_mut() = Some(st));
        ShowWindow(hwnd, SW_SHOW);
        // au premier plan : même si Windows refuse de lui donner le focus, elle passe devant les autres
        SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        SetWindowPos(hwnd, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        SetForegroundWindow(hwnd);
        SetFocus(rec_btn);

        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 {
            // pendant l'enregistrement, Échap et Entrée sont lus par l'enregistreur, pas par la fenêtre
            let recording = STATE.with(|s| s.try_borrow().ok().and_then(|s| s.as_ref().map(|st| st.recording)).unwrap_or(false));
            if recording || IsDialogMessageW(hwnd, &m) == 0 {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        STATE.with(|s| *s.borrow_mut() = None);
        DeleteObject(font as _);
    }
}

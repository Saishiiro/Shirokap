//! Fenêtres à ne jamais filmer (Paramètres › Confidentialité). Une capture ne regarde la fenêtre active
//! qu'une fois ; une vidéo, un clip ou un GIF dure, et on peut passer sur son gestionnaire de mots de
//! passe en plein milieu : `Watched` suit donc la fenêtre active tout du long.

use crate::common::is_blocked;
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED},
    UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow, GetWindow, GetWindowTextW, IsIconic, IsWindowVisible, GW_OWNER},
};

/// Une fenêtre qu'on quitte reste un instant à l'écran (Windows la réduit ou la ferme en fondu).
const LINGER: Duration = Duration::from_millis(300);

/// Les petites fenêtres de Shirokap : elles passent devant les autres sans les remplacer.
const OURS: [&str; 6] = ["Shirokap zone", "Shirokap preview", "Shirokap GIF", "Shirokap notification", "Shirokap menu", "Shirokap pin"];

/// La fenêtre au premier plan, vue d'ici.
enum Front {
    /// son titre contient un des mots
    Listed(isize),
    /// la barre des tâches, Alt+Tab, le menu Démarrer, une boîte de dialogue de la fenêtre surveillée… :
    /// ce qu'il y avait derrière est toujours visible
    Over,
    Other,
}

#[derive(Default)]
pub struct Watched {
    /// la fenêtre surveillée encore à l'écran (0 : aucune)
    hwnd: isize,
    /// quand on l'a quittée
    left: Option<Instant>,
}

impl Watched {
    /// Faut-il cacher l'écran en ce moment ? `words` : les mots des réglages, séparés par des virgules.
    pub fn active(&mut self, words: &str) -> bool {
        if words.trim().is_empty() {
            *self = Watched::default();
            return false;
        }
        let h = unsafe { GetForegroundWindow() } as isize;
        let front = if h != 0 && is_blocked(words, &title_of(h)) {
            Front::Listed(h)
        } else if h == 0 || is_shell(h) || unsafe { GetWindow(h as _, GW_OWNER) } as isize == self.hwnd || OURS.contains(&title_of(h).as_str()) {
            Front::Over
        } else {
            Front::Other
        };
        let still = self.hwnd != 0 && matches!(front, Front::Over) && on_screen(self.hwnd) && is_blocked(words, &title_of(self.hwnd));
        self.step(front, still, Instant::now())
    }

    /// `still` : la fenêtre surveillée est encore à l'écran, avec un titre de la liste.
    fn step(&mut self, front: Front, still: bool, now: Instant) -> bool {
        match front {
            Front::Listed(h) => self.hwnd = h,
            Front::Over if still => {}
            _ if self.hwnd != 0 => {
                self.hwnd = 0;
                self.left = Some(now);
            }
            _ => {}
        }
        self.hwnd != 0 || self.left.is_some_and(|t| now.duration_since(t) < LINGER)
    }
}

fn title_of(h: isize) -> String {
    let mut t = [0u16; 512];
    let n = unsafe { GetWindowTextW(h as _, t.as_mut_ptr(), t.len() as i32) }.max(0) as usize;
    String::from_utf16_lossy(&t[..n])
}

/// Ni fermée, ni réduite, ni mise de côté par Windows (application en veille, autre bureau).
fn on_screen(h: isize) -> bool {
    let mut cloaked = 0u32;
    unsafe {
        let ok = DwmGetWindowAttribute(h as _, DWMWA_CLOAKED as u32, &mut cloaked as *mut u32 as *mut _, 4) == 0;
        IsWindowVisible(h as _) != 0 && IsIconic(h as _) == 0 && !(ok && cloaked != 0)
    }
}

/// Le bureau, la barre des tâches, et les écrans de Windows qui passent devant tout (Alt+Tab, Win+Tab,
/// menu Démarrer…).
pub fn is_shell(h: isize) -> bool {
    let mut class = [0u16; 64];
    let n = unsafe { GetClassNameW(h as _, class.as_mut_ptr(), class.len() as i32) }.max(0) as usize;
    matches!(
        String::from_utf16_lossy(&class[..n]).as_str(),
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "XamlExplorerHostIslandWindow" | "MultitaskingViewFrame" | "TaskSwitcherWnd" | "ForegroundStaging" | "Windows.UI.Core.CoreWindow"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_while_a_watched_window_is_there() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut w = Watched::default();
        assert!(!w.step(Front::Other, false, at(0)));
        assert!(!w.step(Front::Over, false, at(1)));
        assert!(w.step(Front::Listed(7), false, at(10)));
        // Alt+Tab par-dessus : elle est toujours visible derrière
        assert!(w.step(Front::Over, true, at(20)));
        assert!(w.step(Front::Over, true, at(5000)));
        // une autre fenêtre : encore un instant (le fondu de Windows), puis tout revient
        assert!(w.step(Front::Other, false, at(5010)));
        assert!(w.step(Front::Other, false, at(5300)));
        assert!(!w.step(Front::Other, false, at(5311)));
        assert!(!w.step(Front::Over, false, at(5400)));
        // réduite ou fermée depuis la barre des tâches
        assert!(w.step(Front::Listed(9), false, at(6000)));
        assert!(w.step(Front::Over, false, at(6100)));
        assert!(!w.step(Front::Over, false, at(6500)));
    }
}

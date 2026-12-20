//! « Désactiver les animations » (Paramètres › Apparence) : tout apparaît et change d'un coup, dans la
//! galerie comme dans les autres fenêtres (aperçu, notifications, menu du tray…). Le réglage est lu
//! avec la configuration, dans chaque programme.
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

static OFF: AtomicBool = AtomicBool::new(false);

pub fn set_off(off: bool) {
    OFF.store(off, Ordering::Relaxed);
}

/// Animations désactivées ?
pub fn off() -> bool {
    OFF.load(Ordering::Relaxed)
}

/// Durée d'une animation d'egui : 0 quand elles sont désactivées (egui va alors tout de suite au bout).
pub fn t(secs: f32) -> f32 {
    if off() {
        0.0
    } else {
        secs
    }
}

/// Avancement (0 à 1) d'une animation de `secs` commencée à `start` : 1 tout de suite quand elles
/// sont désactivées.
pub fn k(start: Instant, secs: f32) -> f32 {
    if off() {
        1.0
    } else {
        (start.elapsed().as_secs_f32() / secs.max(1e-3)).min(1.0)
    }
}

/// Secondes depuis `start`, pour une animation (une cascade…) : « depuis longtemps » quand elles sont
/// désactivées, tout est alors déjà arrivé.
pub fn since(start: Instant) -> f32 {
    if off() {
        1e6
    } else {
        start.elapsed().as_secs_f32()
    }
}

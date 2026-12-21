//! Le rythme de la fenêtre, pour le journal : quand l'interface saccade, on sait si c'est l'app (son calcul,
//! son dessin) ou l'attente de l'affichage (pilote graphique, écran, Windows). Rien n'est noté tant que
//! tout va bien.
use std::time::{Duration, Instant};

/// Une image plus longue que ça se remarque (secondes).
const SLOW: f32 = 0.05;

pub(super) struct Pace {
    /// début de l'image d'avant, si la suivante était demandée tout de suite (animation, défilement)
    last: Option<Instant>,
    /// calcul de l'image d'avant
    app: f32,
    /// images lentes depuis la dernière ligne : combien, et la pire (total, calcul, dessin)
    slow: u32,
    worst: (f32, f32, f32),
    seen: u32,
    since: Instant,
    lines: u32,
}

impl Pace {
    pub(super) fn new() -> Pace {
        Pace { last: None, app: 0.0, slow: 0, worst: (0.0, 0.0, 0.0), seen: 0, since: Instant::now(), lines: 0 }
    }

    /// Au début d'une image. `cpu` : calcul et dessin de l'image d'avant (sans l'attente de l'écran).
    pub(super) fn begin(&mut self, now: Instant, cpu: f32) {
        let Some(last) = self.last.take() else { return };
        let all = now.duration_since(last).as_secs_f32();
        // (des secondes sans que l'app y soit pour rien : fenêtre réduite, ou tenue par la souris)
        if all < 3.0 || self.app > 1.0 {
            self.add(all, (cpu - self.app).max(0.0));
        }
        // une ligne toutes les 10 secondes au plus, et 100 par séance
        if self.slow > 0 && self.lines < 100 && self.since.elapsed() > Duration::from_secs(10) {
            let (t, app, draw) = self.worst;
            let ms = |s: f32| (s * 1000.0).round();
            crate::common::log(&format!("window: {} slow image(s) out of {}; the slowest took {} ms: app {} ms, drawing {} ms, waiting for the display {} ms", self.slow, self.seen, ms(t), ms(app), ms(draw), ms((t - app - draw).max(0.0))));
            self.lines += 1;
            (self.slow, self.seen, self.worst, self.since) = (0, 0, (0.0, 0.0, 0.0), Instant::now());
        }
    }

    fn add(&mut self, all: f32, draw: f32) {
        self.seen += 1;
        if all > SLOW {
            self.slow += 1;
            if all > self.worst.0 {
                self.worst = (all, self.app, draw);
            }
        }
    }

    /// À la fin du calcul d'une image commencée à `start`. `again` : la suivante est demandée tout de suite.
    pub(super) fn end(&mut self, start: Instant, again: bool) {
        self.app = start.elapsed().as_secs_f32();
        self.last = again.then_some(start);
        // sans suite demandée, le temps jusqu'à la prochaine ne dit rien : seul le calcul compte
        if !again && self.app > SLOW {
            self.add(self.app, 0.0);
        }
    }
}

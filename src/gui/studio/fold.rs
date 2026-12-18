use super::*;

#[derive(Default)]
pub(crate) struct Fold {
    closed: bool,
    remaining: f32,
}

impl Fold {
    pub fn toggle(&mut self) {
        if self.remaining == 0. {
            self.closed = !self.closed;
            self.remaining = 1.;
        }
    }

    pub fn tick(&mut self, dt: f32) {
        self.remaining = (self.remaining - dt / 0.28).max(0.);
    }

    // Lay out content at its final frame coordinates, including clips and hits.
    pub(super) fn layout(&self, f: &mut Frame, mut bounds: Rect, right: bool) -> Option<Rect> {
        let tail = self.remaining.powi(3);
        let folded = if self.closed { 1. - tail } else { tail };
        let travel = if right {
            f.size.x - bounds.x
        } else {
            -bounds.right()
        };
        bounds.x += travel * folded;
        let size = 50.;
        let open_x = if right {
            f.size.x - 370. - size - GAP
        } else {
            282. + GAP
        };
        let x = (open_x + travel * folded).clamp(GAP, f.size.x - size - GAP);
        let button = Rect::new(x, bounds.y, size, size);
        // Even while disabled, the arrow must not start a canvas drag.
        f.panels.push(button);
        let ready = self.remaining == 0.;
        if ready {
            f.hit(button, Msg::TogglePanel(right));
        }
        let hover = ready && button.contains(layout::mouse());
        let angle = folded * std::f32::consts::PI;
        f.panel_control(button, right, hover, if right { -angle } else { angle });
        (!self.closed || !ready).then_some(bounds)
    }
}

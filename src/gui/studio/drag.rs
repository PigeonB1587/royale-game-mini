use crate::{
    booth::{Booth, canvas_pixels_per_unit, canvas_to_world, perspective, world_to_canvas},
    model::ReferenceFrame,
};
use macroquad::prelude::*;
#[derive(Default)]
pub(crate) enum Drag {
    #[default]
    Idle,
    Actor(usize, Vec2),
    Pet(usize, Vec2),
}
impl Drag {
    pub(crate) fn begin(b: &mut Booth, canvas: Rect, mouse: Vec2) -> Self {
        let size = vec2(canvas.w, canvas.h);
        let pixels = canvas_pixels_per_unit(size);
        let point = mouse - vec2(canvas.x, canvas.y);
        let world = Vec2::from(canvas_to_world(point, size));
        let bg = &b.backgrounds[b.background];
        let mut drag = Self::Idle;
        let mut front = f32::INFINITY;
        for (i, c) in b.characters.iter().take(b.active_count()).enumerate() {
            let p = &c.placement;
            let scale = perspective(bg, p.position[1]);
            let pos = c.pet_position(scale);
            for (pet, base, foot, h) in [
                (
                    false,
                    p.position,
                    [p.position[0], p.height],
                    3.7 * scale * p.scale,
                ),
                (true, pos, pos, 1.7 * perspective(bg, pos[1])),
            ] {
                if base[1] > front || pet && (!c.has_pet() || !b.render_options.pets) {
                    continue;
                }
                let at = world_to_canvas(foot, size);
                let h = h * pixels;
                if Rect::new(at.x - h * 0.55, at.y - h, h * 1.1, h + 12.).contains(point) {
                    let delta = Vec2::from(base) - world;
                    front = base[1];
                    b.selected = Some(i);
                    drag = if pet {
                        Self::Pet(i, delta)
                    } else {
                        Self::Actor(i, delta)
                    };
                }
            }
        }
        drag
    }
    pub(crate) fn apply(&self, b: &mut Booth, canvas: Rect, mouse: Vec2) {
        let (i, offset) = match *self {
            Self::Idle => return,
            Self::Actor(i, v) | Self::Pet(i, v) => (i, v),
        };
        let point = mouse - vec2(canvas.x, canvas.y);
        let v = Vec2::from(canvas_to_world(point, vec2(canvas.w, canvas.h))) + offset;
        let x = v.x.clamp(-8.88, 8.88);
        let y = v.y.clamp(-5., 4.5);
        let Some(c) = b.characters.get_mut(i) else {
            return;
        };
        let p = &mut c.placement;
        if matches!(self, Self::Pet(..)) {
            let k = perspective(&b.backgrounds[b.background], p.position[1]);
            p.pet_position = if p.pet_reference == ReferenceFrame::World {
                [x, y]
            } else {
                [(x - p.position[0]) / k, (y - p.position[1]) / k]
            };
        } else {
            p.height += y - p.position[1];
            p.position = [x, y];
        }
    }
}

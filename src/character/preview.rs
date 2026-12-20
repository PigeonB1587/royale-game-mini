//! Fixed room props and animals viewed through the shared Preview camera.

use super::*;
use crate::gui::layout::{self, PREVIEW_ROOT, PREVIEW_STAGE, PreviewCamera};
use macroquad::prelude::{Rect, vec2};

impl Character {
    pub(crate) fn draw_in_room(
        &mut self,
        gem_meta: Option<&crate::booth::SpriteMeta>,
        camera: PreviewCamera,
        lab: bool,
    ) -> Option<(Rect, f32)> {
        let room = camera.visible_room(lab)?;
        let root = Vec3::new(self.placement.position[0], self.placement.height, 0.);
        let world = self.world_matrix(1.);
        let animal = self.controller.combined_renderables();
        let platform = self.preview_platform.as_mut().map(|p| {
            (
                Mat4::from_translation(root - Vec3::Y * (0.10 * self.placement.scale))
                    * Mat4::from_scale(Vec3::splat(0.009 * self.placement.scale)),
                p.combined_renderables(),
            )
        });
        let pet = self.has_pet().then(|| {
            (
                self.pet_matrix(self.pet_position(1.), 1.),
                self.pet.combined_renderables(),
            )
        });
        let gem = self
            .gem(1.)
            .zip(gem_meta)
            .map(|((pos, scale, alpha), meta)| {
                let width = meta.size[0] as f32 / meta.pixels_per_unit * scale[0].abs();
                let height = meta.size[1] as f32 / meta.pixels_per_unit * scale[1].abs();
                let corner = vec2(
                    pos[0] - width * meta.pivot[0],
                    -pos[1] - height * (1. - meta.pivot[1]),
                );
                (corner, vec2(width, height), alpha)
            });

        let screen = camera.screen();
        let stage = preview_stage_matrix(lab, root);
        let view = camera.view() * stage;

        let target = layout::frame_target();
        let (width, height) = target.as_ref().map_or_else(
            || {
                let (width, height) = macroquad::miniquad::window::screen_size();
                (width as i32, height as i32)
            },
            |target| {
                (
                    target.texture.width() as i32,
                    target.texture.height() as i32,
                )
            },
        );
        let (width, height) = (width as f32, height as f32);
        let (sx, sy) = (width / screen.x, height / screen.y);
        let (x, y) = ((room.x * sx).round(), (room.y * sy).round());
        let clip = Some([
            x as i32,
            y as i32,
            ((room.right() * sx).round() - x) as i32,
            ((room.bottom() * sy).round() - y) as i32,
        ]);
        let viewport = [width as i32, height as i32];
        let pass = target
            .as_ref()
            .map(|target| target.render_pass.raw_miniquad_id());

        for (world, parts) in platform
            .iter()
            .chain(std::iter::once(&(world, animal)))
            .chain(pet.iter())
        {
            self.renderer()
                .draw_to(view, *world, parts, pass, viewport, clip);
        }

        let (corner, size, alpha) = gem?;
        let (_, _, gui_scale) = layout::dimensions(screen.x, screen.y);
        let corner = stage.transform_point3(Vec3::new(corner.x, -corner.y, 0.));
        let origin = camera.project(vec2(corner.x, -corner.y)) / gui_scale;
        let size = size * (stage.x_axis.x * camera.zoom() / gui_scale);
        Some((Rect::new(origin.x, origin.y, size.x, size.y), alpha))
    }
}

fn preview_stage_matrix(lab: bool, root: Vec3) -> Mat4 {
    // Fixed world transforms: the lab pod/animal retains its larger framing,
    // while the wardrobe leaves more space around outfits and held equipment.
    let x = PREVIEW_ROOT.x + f32::from(lab) * PREVIEW_STAGE.x;
    Mat4::from_translation(Vec3::new(x, -PREVIEW_ROOT.y, 0.))
        * Mat4::from_scale(Vec3::splat(if lab { 76. } else { 60. }))
        * Mat4::from_translation(-root)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_roots_remain_at_the_same_position_relative_to_the_floor() {
        let root = Vec3::new(0.7, -0.4, 0.);
        for screen in [
            vec2(1280., 720.),
            vec2(1500., 720.),
            vec2(1024., 768.),
            vec2(960., 768.),
            vec2(704., 768.),
        ] {
            for (lab, phase) in [(false, 0.), (true, 1.)] {
                let camera = PreviewCamera::new(screen, phase);
                let p = preview_stage_matrix(lab, root).transform_point3(root);
                let room = camera.room(lab);
                let local = (camera.project(vec2(p.x, -p.y)) - room.point()) / camera.zoom();
                assert!((local - PREVIEW_ROOT).length() < 0.001);
            }
        }
    }
}

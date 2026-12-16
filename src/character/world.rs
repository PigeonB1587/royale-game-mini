//! World.

use super::*;

pub(crate) struct PosedSlot {
    pub bone: String,
    pub name: String,
    pub mesh: SkeletonCombinedRenderable,
}

impl Character {
    pub(crate) fn startup_renderables(&mut self, pets: bool) -> Vec<SkeletonCombinedRenderable> {
        let mut parts = self.controller.combined_renderables();
        if pets && self.has_pet() {
            parts.extend(self.pet.combined_renderables());
        }
        parts
    }

    pub(crate) fn posed_slots(&mut self, pet: bool) -> Vec<PosedSlot> {
        let controller = if pet {
            &mut self.pet
        } else {
            &mut self.controller
        };
        controller
            .renderables()
            .into_iter()
            .filter_map(|part| {
                if part.color.a <= 0.0
                    || part.indices.is_empty()
                    || part.attachment_renderer_object.is_none()
                {
                    return None;
                }
                // SimpleDrawer reports the current draw-order position, not the setup slot index.
                let slot = controller.skeleton.draw_order_at_index(part.slot_index)?;
                let rgba = |c: rusty_spine::Color| [c.r, c.g, c.b, c.a];
                let count = part.vertices.len();
                Some(PosedSlot {
                    bone: slot.bone().data().name().to_owned(),
                    name: slot.data().name().to_owned(),
                    mesh: SkeletonCombinedRenderable {
                        vertices: part.vertices,
                        uvs: part.uvs,
                        indices: part.indices,
                        colors: vec![rgba(part.color); count],
                        dark_colors: vec![rgba(part.dark_color); count],
                        blend_mode: part.blend_mode,
                        premultiplied_alpha: part.premultiplied_alpha,
                        attachment_renderer_object: part.attachment_renderer_object,
                    },
                })
            })
            .collect()
    }

    pub(crate) fn draw_isolated_slot(
        &mut self,
        view: Mat4,
        world: Mat4,
        slot: &mut PosedSlot,
        target: &macroquad::prelude::RenderTarget,
    ) {
        // Capture straight color and coverage using normal blending. The PSD layer
        // applies the original destination-dependent blend when composited.
        let blend = std::mem::replace(&mut slot.mesh.blend_mode, rusty_spine::BlendMode::Normal);
        self.renderer().draw_to(
            view,
            world,
            std::slice::from_ref(&slot.mesh),
            Some(target.render_pass.raw_miniquad_id()),
            [
                target.texture.width() as i32,
                target.texture.height() as i32,
            ],
            None,
        );
        slot.mesh.blend_mode = blend;
    }

    pub fn world_matrix(&self, perspective: f32) -> Mat4 {
        let p = &self.placement;
        Mat4::from_translation(Vec3::new(p.position[0], p.height, 0.0))
            * Mat4::from_rotation_z(p.rotation.to_radians() * if p.face_right { -1.0 } else { 1.0 })
            * Mat4::from_scale(
                Vec3::new(if p.face_right { 1.0 } else { -1.0 }, 1.0, 1.0)
                    * (0.009 * p.scale * perspective),
            )
    }
    pub fn pet_position(&self, perspective: f32) -> [f32; 2] {
        let p = &self.placement;
        if p.pet_reference == ReferenceFrame::World {
            p.pet_position
        } else {
            [
                p.position[0] + p.pet_position[0] * perspective,
                p.position[1] + p.pet_position[1] * perspective,
            ]
        }
    }
    pub fn has_pet(&self) -> bool {
        !self.pet_signature.is_empty()
    }
    pub fn draw_world(
        &mut self,
        view: Mat4,
        perspective: f32,
        target: &macroquad::prelude::RenderTarget,
    ) {
        let renderables = self.controller.combined_renderables();
        let world = self.world_matrix(perspective);
        self.renderer().draw_to(
            view,
            world,
            &renderables,
            Some(target.render_pass.raw_miniquad_id()),
            [
                target.texture.width() as i32,
                target.texture.height() as i32,
            ],
            None,
        );
    }
    pub(crate) fn pet_matrix(&self, position: [f32; 2], perspective: f32) -> Mat4 {
        Mat4::from_translation(Vec3::new(position[0], position[1], 0.0))
            * Mat4::from_scale(
                Vec3::new(
                    if self.placement.pet_face_right {
                        1.0
                    } else {
                        -1.0
                    },
                    1.0,
                    1.0,
                ) * (0.0072 * perspective),
            )
    }
    pub fn draw_pet(
        &mut self,
        view: Mat4,
        position: [f32; 2],
        perspective: f32,
        target: &macroquad::prelude::RenderTarget,
    ) {
        if !self.has_pet() {
            return;
        }
        let world = self.pet_matrix(position, perspective);
        let renderables = self.pet.combined_renderables();
        self.renderer().draw_to(
            view,
            world,
            &renderables,
            Some(target.render_pass.raw_miniquad_id()),
            [
                target.texture.width() as i32,
                target.texture.height() as i32,
            ],
            None,
        );
    }
    /// Position and bone scale for the external level gem (unrotated sibling sprite).
    pub fn gem(&self, perspective: f32) -> Option<([f32; 2], [f32; 2], f32)> {
        if self.animation.action != Action::Emote {
            return None;
        }
        let alpha = self
            .controller
            .skeleton
            .find_slot("gem_template")?
            .color()
            .a;
        if alpha <= 0.0 {
            return None;
        }
        let bone = self.controller.skeleton.find_bone("weapon_free")?;
        let world = self.world_matrix(perspective).transform_point3(Vec3::new(
            bone.world_x(),
            bone.world_y(),
            0.0,
        ));
        Some((
            [world.x, world.y],
            [
                bone.scale_x() * self.placement.scale * perspective,
                bone.scale_y() * self.placement.scale * perspective,
            ],
            alpha,
        ))
    }
}

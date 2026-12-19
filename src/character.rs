//! Spine character loading, animation and placement.
//!
//! Add new characters by dropping their exported files into
//! `assets/spine/characters/<name>/` and appending an entry to [`CHARACTERS`].

use std::sync::Arc;

use glam::{Mat4, Vec3};
use rusty_spine::controller::SkeletonCombinedRenderable;
use rusty_spine::{
    AnimationStateData, Atlas, Physics, SkeletonBinary, SkeletonData,
    controller::{SkeletonController, SkeletonControllerSettings},
    draw::{ColorSpace, CullDirection},
};

use crate::spine_renderer::{self, SpineRenderer};
use crate::wardrobe::Wardrobe;
use crate::{
    animation::AnimationRuntime,
    model::{Action, AnimationData, CharacterData, Placement, ReferenceFrame},
};

struct Assets {
    data: Arc<SkeletonData>,
    state: Arc<AnimationStateData>,
    pet_data: Arc<SkeletonData>,
    pet_state: Arc<AnimationStateData>,
    pet_pma: bool,
}

/// Static description of a character asset.
pub struct CharacterConfig {
    /// Human readable name shown in the HUD.
    pub name: &'static str,
    /// Path to the `.atlas` file (relative to the working directory).
    pub atlas_path: &'static str,
    /// Path to the `.skel.bytes` (or `.json`) skeleton file.
    pub skeleton_path: &'static str,
    /// Optional skin to apply. The bundled asset's `default` skin is only a placeholder, so a
    /// complete skin must be selected.
    pub skin: Option<&'static str>,
    /// Animation to start with. If missing, a sensible default is picked.
    pub animation: Option<&'static str>,
    /// Enable backface culling. Some Spine exports require it, some break with it.
    pub backface_culling: bool,
}

/// Registry of all characters available in the project.
pub const CHARACTERS: &[CharacterConfig] = &[CharacterConfig {
    name: "Character 01",
    atlas_path: crate::assets::CHARACTER_ATLAS,
    skeleton_path: crate::assets::CHARACTER_SKELETON,
    skin: Some("Fox/-Fox"),
    animation: Some("idle/idle"),
    backface_culling: false,
}];

#[derive(Clone, Copy, Debug)]
struct Bounds {
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
}

/// A loaded, animating Spine character.
pub struct Character {
    config: &'static CharacterConfig,
    controller: SkeletonController,
    pet: SkeletonController,
    preview_platform: Option<SkeletonController>,
    renderer: Option<SpineRenderer>,
    bounds: Bounds,
    animation_names: Arc<Vec<String>>,
    wardrobe: Wardrobe,
    assets: Arc<Assets>,
    pub id: String,
    pub level: u32,
    pub animation: AnimationData,
    pub placement: Placement,
    animation_runtime: AnimationRuntime,
    pet_signature: String,
}

impl Character {
    pub fn data(&self) -> CharacterData {
        CharacterData {
            id: self.id.clone(),
            animal: self.wardrobe.characters[self.wardrobe.current_character]
                .inventory_id
                .clone(),
            outfits: std::array::from_fn(|i| {
                self.wardrobe.items[i][self.wardrobe.selected[i]]
                    .inventory_id
                    .clone()
            }),
            equipment: self.wardrobe.equipment.clone(),
            level: self.level,
            animation: self.animation.clone(),
        }
    }

    pub fn restore(&mut self, data: &CharacterData, placement: Placement) -> Result<(), String> {
        self.wardrobe.equipment_catalog.validate(&data.equipment)?;
        let animal = self
            .wardrobe
            .characters
            .iter()
            .position(|c| c.inventory_id == data.animal)
            .ok_or_else(|| format!("Unknown animal {}", data.animal))?;
        let mut selected = [0; 5];
        for (i, id) in data.outfits.iter().enumerate() {
            selected[i] = self.wardrobe.items[i]
                .iter()
                .position(|c| c.inventory_id == *id)
                .ok_or_else(|| format!("Unknown outfit {id}"))?;
        }
        self.wardrobe.current_character = animal;
        self.wardrobe.selected = selected;
        self.wardrobe.equipment = data.equipment.clone();
        self.wardrobe
            .equipment_catalog
            .initialize_loadout(&mut self.wardrobe.equipment);
        self.wardrobe.action = data.animation.action;
        self.wardrobe.apply(&mut self.controller)?;
        self.id = data.id.clone();
        self.level = data.level;
        self.animation = data.animation.clone();
        self.placement = placement;
        self.configure_animation(true)?;
        self.update(0.0);
        Ok(())
    }

    fn configure_animation(&mut self, force: bool) -> Result<(), String> {
        // The developer preset owns this index, including when restoring older saves.
        self.animation.control_track = self.animation.action.control_track();
        // Validate the pet before mutating either animation controller.
        if let Some(pet) = self
            .wardrobe
            .equipment_catalog
            .pet(&self.wardrobe.equipment)
            && self.assets.pet_data.find_skin(&pet.skin).is_none()
        {
            return Err(format!("Unknown pet skin {}", pet.skin));
        }
        self.animation_runtime.configure(
            &mut self.controller,
            &self.animation,
            &self.wardrobe.equipment_catalog,
            &self.wardrobe.equipment,
            force,
        )?;
        self.wardrobe.action = self.animation.action;
        self.configure_cosmetics()?;
        self.configure_pet(force)?;
        Ok(())
    }

    pub fn update(&mut self, delta_seconds: f32) {
        if let Some(platform) = &mut self.preview_platform {
            platform.update(delta_seconds, Physics::Update);
        }
        // Configure/seek can restore setup slots. Bind remapped meshes before
        // evaluating their deform timelines, including a paused first frame.
        self.wardrobe.apply_visibility(&mut self.controller);
        self.animation_runtime
            .update(&mut self.controller, &mut self.animation, delta_seconds);
        if let Some(mut target) = self.controller.skeleton.find_bone_mut("TARGET") {
            let rad = self.placement.target_angle.to_radians()
                * if self.placement.face_right { -1.0 } else { 1.0 };
            target.set_x(rad.cos() * 447.0);
            target.set_y(219.0 + rad.sin() * 447.0);
        }
        let [r, g, b, a] = self.placement.color;
        self.controller
            .skeleton
            .color_mut()
            .set_from_floats(r, g, b, a);
        self.wardrobe.apply_visibility(&mut self.controller);
        self.controller
            .skeleton
            .update_world_transform(Physics::Update);
        self.pet.skeleton.color_mut().set_from_floats(r, g, b, a);
        self.pet.update(
            if self.animation.paused {
                0.0
            } else {
                delta_seconds
            },
            Physics::Update,
        );
        self.animation.pet_animation = if self.has_pet() {
            self.pet
                .animation_state
                .get_current(0)
                .map(|entry| crate::model::PetAnimationData {
                    clip: entry.animation().name().into(),
                    time: entry.track_time(),
                })
        } else {
            None
        };
    }
    pub fn seek(&mut self, time: f32) {
        self.animation_runtime
            .seek(&mut self.controller, &mut self.animation, time);
        self.update(0.0);
    }
    pub fn duration(&self) -> f32 {
        self.animation_runtime
            .duration(&self.controller, self.animation.control_track)
    }

    /// Omit slots for one diagnostic capture. The caller must restore the pose
    /// before returning the character to normal playback.
    pub(crate) fn omit_slots_for_capture(&mut self, slots: &[&str]) {
        for slot in slots {
            self.controller.skeleton.set_attachment(slot, None);
        }
    }
}

/// Replace the whole action, as the Unity controller does when its action changes.
/// Clearing tracks alone leaves the last applied pose on the skeleton. Reset that pose as
/// well, so properties absent from the new animation cannot retain values from the old one.
#[cfg(test)]
fn replace_animation(controller: &mut SkeletonController, name: &str) -> Result<(), String> {
    if controller.skeleton.data().find_animation(name).is_none() {
        return Err(format!("animation '{name}' does not exist"));
    }
    controller.animation_state.clear_tracks();
    controller.skeleton.set_to_setup_pose();
    controller
        .animation_state
        .set_animation_by_name(0, name, true)
        .map_err(|err| format!("{err:?}"))?;
    controller.update(0.0, Physics::Reset);
    Ok(())
}

fn bounds_of(renderables: &[SkeletonCombinedRenderable]) -> Option<Bounds> {
    let mut bounds = Bounds {
        min_x: f32::INFINITY,
        min_y: f32::INFINITY,
        max_x: f32::NEG_INFINITY,
        max_y: f32::NEG_INFINITY,
    };
    let mut any = false;
    for renderable in renderables {
        for vertex in &renderable.vertices {
            any = true;
            bounds.min_x = bounds.min_x.min(vertex[0]);
            bounds.min_y = bounds.min_y.min(vertex[1]);
            bounds.max_x = bounds.max_x.max(vertex[0]);
            bounds.max_y = bounds.max_y.max(vertex[1]);
        }
    }
    any.then_some(bounds)
}

fn usable_animations(skeleton_data: &SkeletonData) -> Vec<String> {
    let names: Vec<String> = skeleton_data
        .animations()
        .map(|animation| animation.name().to_owned())
        .filter(|name| !is_special_animation(name))
        .collect();
    if names.is_empty() {
        skeleton_data
            .animations()
            .map(|animation| animation.name().to_owned())
            .collect()
    } else {
        names
    }
}

fn is_special_animation(name: &str) -> bool {
    name.starts_with("-marketing exports")
        || matches!(
            name,
            "silhouette" | "T-pose" | "TEST" | "TEST2" | "_ball" | "_export_poses"
        )
}

fn pick_default_animation(names: &[String]) -> Option<String> {
    for preferred in ["idle/idle", "idle/idle_menu", "idle/idle_arms", "idle/talk"] {
        if names.iter().any(|name| name == preferred) {
            return Some(preferred.to_owned());
        }
    }
    names
        .iter()
        .find(|name| name.starts_with("idle/"))
        .or_else(|| names.first())
        .cloned()
}

mod appearance;
mod loading;
mod preview;
#[cfg(test)]
mod tests;
mod world;

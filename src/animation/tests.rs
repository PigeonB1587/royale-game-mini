use super::*;
use crate::model::Action;
use rusty_spine::{AnimationStateData, Atlas, SkeletonBinary};
use std::sync::Arc;

fn controller() -> SkeletonController {
    let atlas = Arc::new(Atlas::new_from_file(crate::assets::CHARACTER_ATLAS).unwrap());
    let data = Arc::new(
        SkeletonBinary::new(atlas)
            .read_skeleton_data_file(crate::assets::CHARACTER_SKELETON)
            .unwrap(),
    );
    SkeletonController::new(data.clone(), Arc::new(AnimationStateData::new(data)))
}

#[test]
fn weapon_changes_preserve_base_track_and_invalid_edits_leave_runtime_intact() {
    let mut controller = controller();
    let catalog = Catalog::load().unwrap();
    let mut equipment = EquipmentData::default();
    let mut data = AnimationData::preset(Action::Run);
    let mut runtime = AnimationRuntime::default();
    runtime
        .configure(&mut controller, &data, &catalog, &equipment, true)
        .unwrap();
    runtime.update(&mut controller, &mut data, 0.37);
    let base = data.tracks[0].clone();
    equipment.weapon = Some(
        catalog
            .weapons
            .iter()
            .find(|w| w.spine_aim_anim_key.is_some())
            .unwrap()
            .id
            .clone(),
    );
    runtime
        .configure(&mut controller, &data, &catalog, &equipment, false)
        .unwrap();
    runtime.update(&mut controller, &mut data, 0.0);
    assert_eq!(data.tracks[0], base);
    assert_eq!(data.tracks[1].time, 0.0);
    assert!(data.tracks[1].current_clip.is_some());
    let before = data.clone();
    data.tracks[0].token = "missing/animation".into();
    assert!(
        runtime
            .configure(&mut controller, &data, &catalog, &equipment, false)
            .is_err()
    );
    let mut invalid_restore = before.clone();
    invalid_restore.tracks[0].current_clip = Some("idle/idle".into());
    assert!(
        runtime
            .configure(
                &mut controller,
                &invalid_restore,
                &catalog,
                &equipment,
                true
            )
            .is_err()
    );
    assert_eq!(
        controller
            .animation_state
            .get_current(0)
            .unwrap()
            .track_time(),
        base.time
    );
    data = before;
    equipment.weapon = None;
    runtime
        .configure(&mut controller, &data, &catalog, &equipment, false)
        .unwrap();
    runtime.update(&mut controller, &mut data, 0.0);
    assert_eq!(data.tracks[0], base);
    assert_eq!(data.tracks[1].time, 0.0);
    assert!(data.tracks[1].current_clip.is_none());
}

#[test]
fn initial_transition_seek_pause_speed_loop_and_restore_are_deterministic() {
    let mut controller = controller();
    let catalog = Catalog::load().unwrap();
    let equipment = EquipmentData::default();
    let mut data = AnimationData::default();
    data.tracks.truncate(1);
    data.tracks[0].token = "misc/backpack_open".into();
    data.tracks[0].speed = 2.0;
    data.tracks[0].looping = false;
    let mut runtime = AnimationRuntime::default();
    runtime
        .configure(&mut controller, &data, &catalog, &equipment, true)
        .unwrap();
    let duration = runtime.duration(&controller, 0);
    runtime.update(&mut controller, &mut data, duration * 0.25);
    assert_eq!(
        data.tracks[0].current_clip.as_deref(),
        Some("misc/backpack_open")
    );
    let saved = data.clone();
    runtime.update(&mut controller, &mut data, duration);
    data = saved;
    runtime
        .configure(&mut controller, &data, &catalog, &equipment, true)
        .unwrap();
    data.paused = true;
    runtime.seek(&mut controller, &mut data, duration * 0.75);
    runtime.update(&mut controller, &mut data, 1.0);
    assert_eq!(
        data.tracks[0].current_clip.as_deref(),
        Some("misc/backpack_open")
    );
    assert!((data.tracks[0].time - duration * 0.75).abs() < 0.0001);
    data.paused = false;
    runtime.update(&mut controller, &mut data, duration * 0.25);
    assert_eq!(
        data.tracks[0].current_clip.as_deref(),
        Some("misc/backpack_loop")
    );
    assert!((data.tracks[0].time - duration * 0.25).abs() < 0.0001);
    assert!(!controller.animation_state.get_current(0).unwrap().looping());
    let saved = data.clone();
    runtime
        .configure(&mut controller, &data, &catalog, &equipment, true)
        .unwrap();
    runtime.update(&mut controller, &mut data, 0.0);
    assert_eq!(data, saved);
    // Explicit emote paths must not inherit the selected emote's initial clip.
    let emote = catalog
        .emotes
        .iter()
        .find(|e| e.emote_spine_key_initial.is_some())
        .unwrap();
    assert!(
        resolve(&emote.emote_spine_key, None, Some(emote))
            .initial
            .is_none()
    );
    assert_eq!(
        resolve("emotes/*", None, Some(emote)).initial,
        emote.emote_spine_key_initial
    );
}

#[test]
fn alternate_fire_keeps_frame_remainder_and_respects_pause_and_loop_toggle() {
    let mut controller = controller();
    let catalog = Catalog::load().unwrap();
    let weapon = catalog
        .weapons
        .iter()
        .find(|w| w.spine_atk_alternate_anim_key.is_some())
        .unwrap();
    let equipment = EquipmentData {
        weapon: Some(weapon.id.clone()),
        ..Default::default()
    };
    let mut data = AnimationData::preset(Action::Run);
    data.tracks[1].token = "attacks/*".into();
    let mut runtime = AnimationRuntime::default();
    runtime
        .configure(&mut controller, &data, &catalog, &equipment, true)
        .unwrap();
    let first = weapon.spine_atk_anim_key.as_ref().unwrap();
    let second = weapon.spine_atk_alternate_anim_key.as_ref().unwrap();
    let period_a = controller
        .skeleton
        .data()
        .find_animation(first)
        .unwrap()
        .duration()
        + weapon.shot_interval;
    let period_b = controller
        .skeleton
        .data()
        .find_animation(second)
        .unwrap()
        .duration()
        + weapon.shot_interval;
    let remainder = period_b * 0.3;
    runtime.update(
        &mut controller,
        &mut data,
        (period_a + period_b) * 3.0 + period_a + remainder,
    );
    assert_eq!(data.tracks[1].current_clip.as_ref(), Some(second));
    assert!((data.tracks[1].time - remainder).abs() < 0.0001);
    data.paused = true;
    let saved = data.clone();
    runtime
        .configure(&mut controller, &data, &catalog, &equipment, true)
        .unwrap();
    runtime.update(&mut controller, &mut data, 8.0);
    assert_eq!(data, saved);
    data.paused = false;
    data.tracks[1].looping = false;
    runtime.update(&mut controller, &mut data, period_b * 2.0);
    assert_eq!(data.tracks[1].current_clip.as_ref(), Some(second));
    data.tracks[1].looping = true;
    runtime.update(&mut controller, &mut data, period_a * 0.1);
    assert_eq!(data.tracks[1].current_clip.as_ref(), Some(second));
    assert!((data.tracks[1].time - remainder - period_a * 0.1).abs() < 0.0001);
}

#[test]
fn all_presets_weapon_tokens_and_emote_initials_resolve_on_actual_skeleton() {
    let atlas = Arc::new(Atlas::new_from_file(crate::assets::CHARACTER_ATLAS).unwrap());
    let data = Arc::new(
        SkeletonBinary::new(atlas)
            .read_skeleton_data_file(crate::assets::CHARACTER_SKELETON)
            .unwrap(),
    );
    let mut controller =
        SkeletonController::new(data.clone(), Arc::new(AnimationStateData::new(data)));
    let catalog = Catalog::load().unwrap();
    let mut e = EquipmentData::default();
    let mut runtime = AnimationRuntime::default();
    for action in Action::ALL {
        runtime
            .configure(
                &mut controller,
                &AnimationData::preset(action),
                &catalog,
                &e,
                true,
            )
            .unwrap();
    }
    let mut failures = vec![];
    for weapon in &catalog.weapons {
        e.weapon = Some(weapon.id.clone());
        for token in ["aim/*", "attacks/*", "reload/*"] {
            let mut a = AnimationData::default();
            a.tracks[1].token = token.into();
            if let Err(error) = runtime.configure(&mut controller, &a, &catalog, &e, true) {
                failures.push(format!("{}: {error}", weapon.id));
            }
        }
    }
    for emote in &catalog.emotes {
        e.emote = Some(emote.id.clone());
        if let Err(error) = runtime.configure(
            &mut controller,
            &AnimationData::preset(Action::Emote),
            &catalog,
            &e,
            true,
        ) {
            failures.push(format!("{}: {error}", emote.id));
        }
    }
    assert!(
        failures.is_empty(),
        "{} animation failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
#[test]
fn appearance_reapply_preserves_tracks_and_seek_restores_pose() {
    let atlas = Arc::new(Atlas::new_from_file(crate::assets::CHARACTER_ATLAS).unwrap());
    let data = Arc::new(
        SkeletonBinary::new(atlas)
            .read_skeleton_data_file(crate::assets::CHARACTER_SKELETON)
            .unwrap(),
    );
    let mut controller =
        SkeletonController::new(data.clone(), Arc::new(AnimationStateData::new(data)));
    let catalog = Catalog::load().unwrap();
    let e = EquipmentData::default();
    let mut a = AnimationData::preset(Action::Run);
    let mut runtime = AnimationRuntime::default();
    runtime
        .configure(&mut controller, &a, &catalog, &e, true)
        .unwrap();
    runtime.update(&mut controller, &mut a, 0.35);
    let time = controller
        .animation_state
        .get_current(0)
        .unwrap()
        .track_time();
    runtime
        .configure(&mut controller, &a, &catalog, &e, false)
        .unwrap();
    assert_eq!(
        controller
            .animation_state
            .get_current(0)
            .unwrap()
            .track_time(),
        time
    );
    a.paused = true;
    runtime.update(&mut controller, &mut a, 1.0);
    assert_eq!(
        controller
            .animation_state
            .get_current(0)
            .unwrap()
            .track_time(),
        time
    );
    runtime.seek(&mut controller, &mut a, 0.1);
    assert!(
        (controller
            .animation_state
            .get_current(0)
            .unwrap()
            .track_time()
            - 0.1)
            .abs()
            < 0.0001
    );
    assert!(
        controller
            .skeleton
            .bones()
            .all(|b| b.world_x().is_finite() && b.world_y().is_finite())
    );
}

fn cosmetics_character() -> (SkeletonController, crate::wardrobe::Wardrobe) {
    let atlas = Arc::new(Atlas::new_from_file(crate::assets::CHARACTER_ATLAS).unwrap());
    let data = Arc::new(
        SkeletonBinary::new(atlas.clone())
            .read_skeleton_data_file(crate::assets::CHARACTER_SKELETON)
            .unwrap(),
    );
    let wardrobe = crate::wardrobe::Wardrobe::load(data.clone(), atlas, "Fox/-Fox").unwrap();
    let controller = SkeletonController::new(data.clone(), Arc::new(AnimationStateData::new(data)));
    (controller, wardrobe)
}

#[test]
fn cosmetic_lenses_rotate_and_preserve_pause_seek_restore_and_other_roles() {
    let (mut controller, mut wardrobe) = cosmetics_character();
    wardrobe.selected[2] = wardrobe.items[2]
        .iter()
        .position(|item| item.inventory_id == "GlassesPinwheelAnimated")
        .unwrap();
    wardrobe.apply(&mut controller).unwrap();
    let mut data = AnimationData::default();
    let mut runtime = AnimationRuntime::default();
    runtime
        .configure(
            &mut controller,
            &data,
            &wardrobe.equipment_catalog,
            &wardrobe.equipment,
            true,
        )
        .unwrap();
    runtime
        .configure_cosmetics(
            &mut controller,
            &mut data,
            wardrobe.uses_cosmetics_animation(),
        )
        .unwrap();
    wardrobe.apply_visibility(&mut controller);
    runtime.update(&mut controller, &mut data, 0.5);
    for name in ["rotate_L", "rotate_R"] {
        assert!((controller.skeleton.find_bone(name).unwrap().rotation() + 90.0).abs() < 0.001);
    }
    assert_eq!(data.cosmetics_time, Some(0.5));
    data.paused = true;
    runtime.update(&mut controller, &mut data, 1.0);
    assert_eq!(data.cosmetics_time, Some(0.5));
    runtime.seek(&mut controller, &mut data, 1.5);
    assert!(
        (controller
            .skeleton
            .find_bone("rotate_L")
            .unwrap()
            .rotation()
            + 270.0)
            .abs()
            < 0.001
    );

    let (mut other, mut other_wardrobe) = cosmetics_character();
    other_wardrobe.selected = wardrobe.selected;
    other_wardrobe.apply(&mut other).unwrap();
    let saved = data.clone();
    let mut restored = AnimationRuntime::default();
    restored
        .configure(
            &mut other,
            &data,
            &other_wardrobe.equipment_catalog,
            &other_wardrobe.equipment,
            true,
        )
        .unwrap();
    restored
        .configure_cosmetics(&mut other, &mut data, true)
        .unwrap();
    other_wardrobe.apply_visibility(&mut other);
    restored.update(&mut other, &mut data, 0.0);
    assert_eq!(data, saved);
    runtime
        .configure_cosmetics(&mut controller, &mut data, false)
        .unwrap();
    assert!(
        controller
            .animation_state
            .get_current(COSMETICS_TRACK)
            .is_none()
    );
    assert!(
        controller
            .skeleton
            .find_bone("rotate_L")
            .unwrap()
            .rotation()
            .abs()
            < 0.001
    );
    assert!((other.skeleton.find_bone("rotate_L").unwrap().rotation() + 270.0).abs() < 0.001);
}

#[test]
fn remapped_cosmetic_mesh_receives_original_deform_timeline() {
    let (mut controller, mut wardrobe) = cosmetics_character();
    wardrobe.selected[0] = wardrobe.items[0]
        .iter()
        .position(|item| item.inventory_id == "ClothesNecklaceCarlCoin")
        .unwrap();
    wardrobe.apply(&mut controller).unwrap();
    let mut data = AnimationData::default();
    let mut runtime = AnimationRuntime::default();
    runtime
        .configure(
            &mut controller,
            &data,
            &wardrobe.equipment_catalog,
            &wardrobe.equipment,
            true,
        )
        .unwrap();
    runtime
        .configure_cosmetics(&mut controller, &mut data, true)
        .unwrap();
    wardrobe.apply_visibility(&mut controller);
    let deform = |controller: &SkeletonController| {
        let slot = controller.skeleton.find_slot("costumes_tie").unwrap();
        unsafe {
            let slot = &*slot.c_ptr();
            if slot.deformCount == 0 {
                return vec![];
            }
            std::slice::from_raw_parts(slot.deform, slot.deformCount as usize).to_vec()
        }
    };
    runtime.update(&mut controller, &mut data, 0.25);
    let first = deform(&controller);
    assert!(!first.is_empty(), "Remapped mesh lost its deform timeline");
    runtime.update(&mut controller, &mut data, 0.5);
    assert_ne!(first, deform(&controller));
}

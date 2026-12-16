use super::*;
use crate::model::EquipmentData;

#[test]
fn lab_preview_has_its_own_unarmed_animal_and_lab_idle_track() {
    let mut source = Character::load(&CHARACTERS[0]).unwrap();
    source.choose(Some(1), 1);
    let mut dressing = source.preview_copy().unwrap();
    let mut lab = source.lab_preview_copy().unwrap();

    assert_ne!(lab.id, dressing.id);
    assert_eq!(lab.skin_name(), dressing.skin_name());
    assert_eq!(lab.wardrobe.selected, [0; 5]);
    assert_eq!(dressing.wardrobe.selected, source.wardrobe.selected);
    assert_eq!(lab.wardrobe.equipment, EquipmentData::default());
    assert!(lab.preview_platform.is_none());
    assert!(dressing.preview_platform.is_some());

    lab.update(0.2);
    assert_eq!(
        lab.animation.tracks[0].current_clip.as_deref(),
        Some("menu/lab_idle")
    );
    assert!(lab.animation.tracks[0].time > 0.);
    assert!(
        lab.posed_slots(false)
            .iter()
            .any(|slot| slot.name.ends_with("pod_back"))
    );
    assert!(
        !dressing
            .posed_slots(false)
            .iter()
            .any(|slot| slot.name.ends_with("pod_back"))
    );
    assert_eq!(dressing.animation.tracks[0].time, 0.);
    dressing.choose(None, 1);
    lab.choose(None, dressing.wardrobe.current_character);
    assert_eq!(lab.skin_name(), dressing.skin_name());
    assert_eq!(
        lab.animation.tracks[0].current_clip.as_deref(),
        Some("menu/lab_idle")
    );
    assert_ne!(
        source.wardrobe.current_character,
        lab.wardrobe.current_character
    );
}

fn bone_pose(controller: &SkeletonController) -> Vec<[f32; 7]> {
    controller
        .skeleton
        .bones()
        .map(|bone| {
            [
                bone.x(),
                bone.y(),
                bone.rotation(),
                bone.scale_x(),
                bone.scale_y(),
                bone.shear_x(),
                bone.shear_y(),
            ]
        })
        .collect()
}

#[test]
fn returning_to_idle_does_not_depend_on_previous_animation() {
    // Exercise the actual exported timelines without creating a graphics context.
    let config = &CHARACTERS[0];
    let atlas = Arc::new(Atlas::new_from_file(config.atlas_path).unwrap());
    let data = Arc::new(
        SkeletonBinary::new(atlas)
            .read_skeleton_data_file(config.skeleton_path)
            .unwrap(),
    );
    let state_data = Arc::new(AnimationStateData::new(data.clone()));
    let mut controller = SkeletonController::new(data.clone(), state_data);
    controller
        .skeleton
        .set_skin_by_name(config.skin.unwrap())
        .unwrap();
    replace_animation(&mut controller, "idle/idle").unwrap();
    let expected = bone_pose(&controller);

    for name in usable_animations(&data) {
        replace_animation(&mut controller, &name).unwrap();
        for _ in 0..30 {
            controller.update(1.0 / 60.0, Physics::Update);
        }
        replace_animation(&mut controller, "idle/idle").unwrap();
        for (index, (actual, expected)) in bone_pose(&controller).iter().zip(&expected).enumerate()
        {
            for (actual, expected) in actual.iter().zip(expected) {
                assert!(
                    (actual - expected).abs() < 0.0001,
                    "bone {index} retained pose after {name}: {actual} != {expected}"
                );
            }
        }
    }
}

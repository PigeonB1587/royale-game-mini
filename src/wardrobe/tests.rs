use super::*;
use rusty_spine::{AnimationStateData, SkeletonBinary};
mod motion;

#[test]
fn item_descriptions_follow_the_selected_language_and_fall_back_cleanly() {
    let mut languages: Translations = serde_json::from_str(crate::assets::LANGUAGES).unwrap();
    let mut descriptions = Translations::new();
    descriptions.insert(
        "EVENT ITEM".into(),
        languages.remove("ItemDescrip.EVENT ITEM").unwrap(),
    );
    descriptions
        .get_mut("EVENT ITEM")
        .unwrap()
        .insert("blank".into(), "  ".into());
    for (language, expected) in [
        ("schinese", "活动物品"),
        ("tchinese", "活動物品"),
        ("japanese", "イベントアイテム"),
        ("blank", "EVENT ITEM"),
    ] {
        assert_eq!(
            localized_description(&descriptions, language, "EVENT ITEM"),
            expected
        );
    }
    assert_eq!(
        localized_description(&descriptions, "schinese", "Unlisted description"),
        "Unlisted description"
    );
    assert_eq!(localized_description(&descriptions, "schinese", " "), "");
}

#[test]
fn front_sleeves_retain_their_own_deform_timeline() {
    let atlas = Arc::new(Atlas::new_from_file(crate::assets::CHARACTER_ATLAS).unwrap());
    let data = Arc::new(
        SkeletonBinary::new(atlas.clone())
            .read_skeleton_data_file(crate::assets::CHARACTER_SKELETON)
            .unwrap(),
    );
    let mut wardrobe = Wardrobe::load(data.clone(), atlas, "Fox/-Fox").unwrap();
    let mut controller = SkeletonController::new(
        data.clone(),
        Arc::new(AnimationStateData::new(data.clone())),
    );
    wardrobe.selected[1] = wardrobe.items[1]
        .iter()
        .position(|i| i.inventory_id == "ClothesJacketBrown")
        .unwrap();
    wardrobe.apply(&mut controller).unwrap();
    let skin = data.find_skin("default").unwrap();
    unsafe {
        let name = CString::new("sleeve_long_template").unwrap();
        for side in ["R", "L"] {
            let front = format!("costumes_{side}_sleeve_front");
            let back = format!("costumes_{side}_sleeve");
            let template = spSkin_getAttachment(
                skin.c_ptr(),
                data.find_slot(&front).unwrap().index() as i32,
                name.as_ptr(),
            )
            .cast::<spMeshAttachment>();
            let back_template = spSkin_getAttachment(
                skin.c_ptr(),
                data.find_slot(&back).unwrap().index() as i32,
                name.as_ptr(),
            )
            .cast::<spMeshAttachment>();
            let active = controller
                .skeleton
                .find_slot(&front)
                .unwrap()
                .attachment()
                .unwrap()
                .c_ptr()
                .cast::<spMeshAttachment>();
            assert_ne!(
                (*template).super_0.timelineAttachment,
                (*back_template).super_0.timelineAttachment
            );
            assert_eq!(
                (*active).super_0.timelineAttachment,
                (*template).super_0.timelineAttachment
            );
            assert_ne!(
                active, template,
                "Cosmetics must not mutate shared templates"
            );
        }
    }
    drop(controller);
}

#[test]
fn all_weapon_skins_and_umbrellas_build_and_entities_are_independent() {
    let atlas = Arc::new(Atlas::new_from_file(crate::assets::CHARACTER_ATLAS).unwrap());
    let data = Arc::new(
        SkeletonBinary::new(atlas.clone())
            .read_skeleton_data_file(crate::assets::CHARACTER_SKELETON)
            .unwrap(),
    );
    let state = Arc::new(AnimationStateData::new(data.clone()));
    let mut first = SkeletonController::new(data.clone(), state.clone());
    let mut wardrobe = Wardrobe::load(data.clone(), atlas, "Fox/-Fox").unwrap();
    wardrobe.apply(&mut first).unwrap();
    let mut second = SkeletonController::new(data.clone(), state);
    let mut other = wardrobe.fork();
    other.apply(&mut second).unwrap();
    let original: Vec<_> = second
        .skeleton
        .slots()
        .map(|s| s.attachment().map(|a| a.c_ptr()))
        .collect();
    let mut failures = vec![];
    let categories = wardrobe.equipment_catalog.categories.clone();
    for (category, c) in categories.iter().enumerate() {
        if !matches!(
            c.kind,
            equipment::CategoryKind::Weapon | equipment::CategoryKind::Umbrella
        ) {
            continue;
        }
        wardrobe.equipment = EquipmentData::default();
        for (index, entry) in c.entries.iter().enumerate() {
            wardrobe
                .equipment_catalog
                .choose(&mut wardrobe.equipment, category, index);
            // Configuration and held weapon are intentionally independent.
            wardrobe.equipment.weapon = entry
                .weapon
                .map(|weapon| wardrobe.equipment_catalog.weapons[weapon].id.clone());
            wardrobe.action = if matches!(c.kind, equipment::CategoryKind::Umbrella) {
                Action::Umbrella
            } else {
                Action::Idle
            };
            match wardrobe.apply(&mut first) {
                Err(error) => failures.push(format!("{}/{}, {error}", c.label, entry.id)),
                Ok(()) => {
                    first.update(0.05, Physics::Update);
                    wardrobe.apply_visibility(&mut first);
                    let mesh = first.combined_renderables();
                    assert!(
                        mesh.iter()
                            .all(|r| r.vertices.iter().flatten().all(|v| v.is_finite())),
                        "{}",
                        entry.id
                    );
                }
            }
        }
    }
    assert_eq!(
        second
            .skeleton
            .slots()
            .map(|s| s.attachment().map(|a| a.c_ptr()))
            .collect::<Vec<_>>(),
        original
    );
    assert_eq!(other.equipment.weapon.as_deref(), Some("MeleeKatana"));
    assert!(Arc::ptr_eq(&wardrobe.items, &other.items));
    assert!(
        failures.is_empty(),
        "{} equipment failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
    drop(first);
    drop(second);
}

#[test]
fn configured_outfits_and_characters_rebuild_without_residue() {
    let atlas = Arc::new(Atlas::new_from_file(crate::assets::CHARACTER_ATLAS).unwrap());
    let data = Arc::new(
        SkeletonBinary::new(atlas.clone())
            .read_skeleton_data_file(crate::assets::CHARACTER_SKELETON)
            .unwrap(),
    );
    let mut wardrobe = Wardrobe::load(data.clone(), atlas, "Fox/-Fox").unwrap();
    assert_eq!(
        wardrobe.characters.len(),
        read::<Vec<CharacterItem>>("characters").unwrap().len(),
        "All configured skins and base skins must exist in the skeleton"
    );
    // Equipment attachments are copied on every rebuild. Compare only the
    // shared character attachments when checking that clothing was cleared.
    wardrobe.equipment = EquipmentData::default();
    let mut controller =
        SkeletonController::new(data.clone(), Arc::new(AnimationStateData::new(data)));
    wardrobe.apply(&mut controller).unwrap();
    let initial_character = wardrobe.current_character;
    let initial_visible = wardrobe.visible.clone();
    let initial_hidden = wardrobe.hidden.clone();
    let initial_attachments: Vec<_> = controller
        .skeleton
        .slots()
        .map(|slot| slot.attachment().map(|a| a.c_ptr()))
        .collect();
    let mut failures = vec![];
    for category in 0..5 {
        for index in 0..wardrobe.items[category].len() {
            wardrobe.selected[category] = index;
            if let Err(error) = wardrobe.apply(&mut controller) {
                failures.push(format!(
                    "{}: {error}",
                    wardrobe.items[category][index].inventory_id
                ));
            } else {
                controller.update(1.0 / 60.0, Physics::Update);
                wardrobe.apply_visibility(&mut controller);
                let _ = controller.combined_renderables();
            }
        }
        wardrobe.selected[category] = 0;
    }
    // Verify #BASE_ANIMAL templates and character flags across the catalog.
    wardrobe.selected = [1; 5];
    for index in 0..wardrobe.characters.len() {
        wardrobe.current_character = index;
        if let Err(error) = wardrobe.apply(&mut controller) {
            failures.push(format!(
                "{}: {error}",
                wardrobe.characters[index].inventory_id
            ));
        }
    }
    wardrobe.selected = [0; 5];
    wardrobe.current_character = initial_character;
    wardrobe.apply(&mut controller).unwrap();
    assert_eq!(wardrobe.visible, initial_visible);
    assert_eq!(wardrobe.hidden, initial_hidden);
    let cleared_attachments: Vec<_> = controller
        .skeleton
        .slots()
        .map(|slot| slot.attachment().map(|a| a.c_ptr()))
        .collect();
    assert_eq!(
        initial_attachments, cleared_attachments,
        "Clearing the outfit must restore the original character attachments"
    );
    assert!(
        failures.is_empty(),
        "{} invalid combinations:\n{}",
        failures.len(),
        failures.join("\n")
    );
    // Drop the skeleton before its custom skin, matching Character's field order.
    drop(controller);
}

use super::*;
#[test]
fn categories_preserve_original_items_without_synthetic_none() {
    let catalog = Catalog::load().unwrap();
    let umbrellas = catalog
        .categories
        .iter()
        .find(|c| matches!(c.kind, CategoryKind::Umbrella))
        .unwrap();
    assert_eq!(
        umbrellas.entries.iter().map(|e| &e.id).collect::<Vec<_>>(),
        catalog
            .umbrellas
            .iter()
            .map(|e| &e.inventory_id)
            .collect::<Vec<_>>()
    );
    let pets = catalog
        .categories
        .iter()
        .find(|c| matches!(c.kind, CategoryKind::Pet))
        .unwrap();
    assert_eq!(
        pets.entries.iter().map(|e| &e.id).collect::<Vec<_>>(),
        catalog.pets.iter().map(|e| &e.id).collect::<Vec<_>>()
    );
    assert!(
        catalog
            .categories
            .iter()
            .flat_map(|c| &c.entries)
            .all(|e| e.id != "None")
    );
    let mut equipment = EquipmentData::default();
    catalog.initialize_loadout(&mut equipment);
    assert_eq!(equipment.umbrella.as_deref(), Some("UmbrellaBaseRed"));
    assert_eq!(equipment.pet.as_deref(), Some("Pet_**Null**"));
    for category in 0..catalog.categories.len() {
        assert_eq!(catalog.selected(&equipment, category), 0);
    }
}
#[test]
fn flat_weapons_use_stable_skins_and_composed_icon_paths() {
    let catalog = Catalog::load().unwrap();
    assert_eq!(
        catalog
            .categories
            .iter()
            .filter(|c| c.label.starts_with("Weapon-"))
            .count(),
        27
    );
    assert_eq!(catalog.categories[0].label, "Weapon-Melee");
    assert!(
        catalog
            .categories
            .iter()
            .flat_map(|c| &c.entries)
            .all(|entry| {
                entry
                    .weapon
                    .is_none_or(|index| catalog.weapons[index].weapon_class != "Grenade")
            })
    );
    assert_eq!(
        catalog.categories[0].entries.len(),
        catalog
            .weapons
            .iter()
            .filter(|weapon| weapon.weapon_class == "Melee")
            .count()
    );
    let ak = catalog
        .categories
        .iter()
        .position(|c| c.label == "Weapon-AK47")
        .unwrap();
    let mut a = EquipmentData::default();
    let b = EquipmentData::default();
    catalog.choose(&mut a, ak, 2);
    assert!(a.weapon.is_none());
    assert!(b.weapon.is_none());
    assert_eq!(catalog.selected(&a, ak), 2);
    for c in &catalog.categories {
        for e in &c.entries {
            assert!(
                std::path::Path::new(&crate::gui::icons::path(&e.icon)).exists(),
                "missing {}",
                e.icon
            );
        }
    }
    a.weapon = Some("GunAK".into());
    assert!(
        catalog
            .weapon_parts(&a)
            .iter()
            .all(|p| !p.region.contains('<'))
    );
    catalog.validate(&a).unwrap();
}

#[test]
fn preview_loadout_keeps_each_gun_skin_and_never_selects_booth_equipment() {
    let catalog = Catalog::load().unwrap();
    let mut equipment = EquipmentData {
        weapon: Some("GunPistol".into()),
        emote: Some("EmoteWave".into()),
        ..Default::default()
    };
    for (category, c) in catalog.categories.iter().enumerate() {
        if matches!(c.kind, CategoryKind::Weapon) {
            let chosen = c.entries.len() - 1;
            catalog.choose(&mut equipment, category, chosen);
            assert_eq!(catalog.selected(&equipment, category), chosen);
        } else if matches!(c.kind, CategoryKind::Emote) {
            assert_eq!(c.entries.len(), catalog.emotes.len());
            assert_eq!(c.entries[0].id, "EmoteDanceBasic");
            for (index, e) in c.entries.iter().enumerate() {
                assert_eq!(e.id, catalog.emotes[index].id);
            }
            catalog.choose(&mut equipment, category, 0);
            assert_eq!(catalog.configured_emote(&equipment), "EmoteDanceBasic");
            assert_eq!(catalog.selected(&equipment, category), 0);
        }
    }
    assert_eq!(equipment.weapon.as_deref(), Some("GunPistol"));
    assert_eq!(equipment.emote.as_deref(), Some("EmoteWave"));
    for (category, c) in catalog
        .categories
        .iter()
        .enumerate()
        .filter(|(_, c)| c.label.starts_with("Weapon-") && c.label != "Weapon-Melee")
    {
        assert_eq!(catalog.selected(&equipment, category), c.entries.len() - 1);
    }
    let booth = catalog.booth_weapons(&equipment);
    assert_eq!(booth.len(), 27);
    assert!(booth.iter().all(|entry| {
        entry
            .weapon
            .is_none_or(|i| catalog.weapons[i].weapon_class != "Grenade")
    }));
    catalog.validate(&equipment).unwrap();
    let mut other = equipment.clone();
    catalog.choose(&mut other, 0, 0);
    assert_eq!(catalog.configured_melee(&other), Some("MeleeKatana"));
    assert!(catalog.configured_melee(&equipment).is_some());
}

#[test]
fn legacy_selection_migrates_without_changing_actual_equipment() {
    let catalog = Catalog::load().unwrap();
    let mut equipment: EquipmentData = serde_json::from_str(
        r#"{
        "weapon":"MeleeKatana", "emote":"EmoteWave", "gun_skins":{"GunAK":"grey"}
    }"#,
    )
    .unwrap();
    assert!(equipment.loadout.is_none());
    catalog.initialize_loadout(&mut equipment);
    assert_eq!(equipment.weapon.as_deref(), Some("MeleeKatana"));
    assert_eq!(equipment.emote.as_deref(), Some("EmoteWave"));
    assert_eq!(catalog.configured_melee(&equipment), Some("MeleeKatana"));
    assert_eq!(catalog.configured_emote(&equipment), "EmoteWave");
    catalog.validate(&equipment).unwrap();
    equipment.loadout.as_mut().unwrap().emote = "missing".into();
    assert!(catalog.validate(&equipment).is_err());
    let mut empty = EquipmentData::default();
    catalog.initialize_loadout(&mut empty);
    assert_eq!(catalog.configured_emote(&empty), "EmoteDanceBasic");
    assert!(catalog.emote(&empty).is_none());
    assert!(empty.weapon.is_none());
}

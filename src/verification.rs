//! Opt-in desktop rendering smoke check (`--verify-booth OUTPUT_DIRECTORY`).
//! Uses the same controllers, save/load and capture paths as the interactive app.
use crate::{
    booth::Booth,
    gui,
    model::{Action, ReferenceFrame, Watermark},
};
use macroquad::prelude::*;
use std::path::Path;

pub fn psd(booth: &mut Booth, directory: &Path) -> Result<(), String> {
    use crate::booth::PsdMode;
    let stage = directory.join("simple");
    let adventure = directory.join("adventure");
    for dir in [&stage, &adventure] {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    booth.characters[0].set_action(Action::Run);
    let (w, h) = (640, 360);
    booth.capture_to(&directory.join("reference.png"), w, h)?;
    booth.write_psd_export(&stage, w, h, PsdMode::Stage)?;
    booth.write_psd_export(&adventure, w, h, PsdMode::Adventure)?;
    let manifest: serde_json::Value = serde_json::from_slice(
        &std::fs::read(adventure.join("atlas.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let pages = manifest["pages"].as_array().ok_or("Missing atlas pages")?;
    let pages = pages
        .iter()
        .map(|page| {
            image::open(adventure.join(page.as_str().unwrap()))
                .map(|img| img.to_rgba8())
                .map_err(|e| e.to_string())
        })
        .collect::<Result<Vec<_>, _>>()?;
    let parts = manifest["parts"].as_array().ok_or("Missing atlas parts")?;
    if parts.len() <= 1 {
        return Err("Adventure export did not split the role into visible attachments".into());
    }
    for part in parts {
        let page = &pages[part["page"].as_u64().unwrap() as usize];
        let r = &part["atlas"];
        let [x, y, w, h] = ["x", "y", "width", "height"].map(|key| r[key].as_u64().unwrap() as u32);
        if !(y..y + h).any(|y| (x..x + w).any(|x| page.get_pixel(x, y).0[3] != 0)) {
            return Err(format!("Fully transparent entry: {}", part["layer"]));
        }
    }
    let transparent = directory.join("transparent");
    std::fs::create_dir_all(&transparent).map_err(|e| e.to_string())?;
    booth.switch_background(0);
    booth.transparent = true;
    booth.capture_to(&directory.join("reference-transparent.png"), w, h)?;
    booth.write_psd_export(&transparent, w, h, PsdMode::Stage)?;
    println!(
        "Verified {} visible Spine slots on {} atlas page(s)",
        parts.len(),
        pages.len()
    );
    Ok(())
}

/// Exercises the actual GPU readback, cloned scene and async ffmpeg lifecycle.
pub async fn recorder(
    booth: &mut Booth,
    directory: &Path,
    font: &Font,
    bold: &Font,
) -> Result<(), String> {
    use crate::recorder::{Options, Recorder};
    std::fs::create_dir_all(directory).map_err(|e| e.to_string())?;
    booth.characters[0].set_action(Action::Run);
    booth.characters[0].animation.paused = true;
    booth.add()?;
    booth.characters[1].placement.position = [2.0, -2.8];
    booth.characters[1].placement.height = -2.8;
    booth.characters[1].set_action(Action::Roll);
    booth.characters[1].animation.paused = true;
    booth.selected = Some(0);
    let original = booth.characters[0].data();
    let placement = booth.characters[0].placement.clone();
    let mut recorder = Recorder::default();
    let mut results = Vec::new();
    for (index, (fps, transparent)) in [(10, false), (20, true), (25, true), (50, false)]
        .into_iter()
        .enumerate()
    {
        if transparent {
            let green = booth
                .backgrounds
                .iter()
                .position(|bg| bg.transparency_option)
                .ok_or("Missing green backdrop")?;
            booth.switch_background(green);
        }
        booth.transparent = transparent;
        let speed = if index == 2 { 0.5 } else { 1.0 };
        let c = &mut booth.characters[0];
        c.animation.tracks[c.animation.control_track].speed = speed;
        let duration = c.duration() / speed;
        let options = Options {
            width: if index == 2 { 240 } else { 320 },
            height: if index == 2 { 240 } else { 180 },
            fps,
            colors: [64, 128, 256, 128][index],
            dither: index > 0,
        };
        let before: Vec<_> = booth
            .characters
            .iter()
            .map(|c| (c.data(), c.placement.clone()))
            .collect();
        recorder.start(booth, options, directory)?;
        if recorder.start(booth, options, directory).is_ok() {
            return Err("Recorder allowed two simultaneous jobs".into());
        }
        let started = std::time::Instant::now();
        let path = loop {
            if started.elapsed().as_secs() > 90 {
                return Err("Recorder timed out".into());
            }
            if let Some(result) = recorder.tick() {
                break result?;
            }
            clear_background(BLACK);
            next_frame().await;
        };
        if booth
            .characters
            .iter()
            .map(|c| (c.data(), c.placement.clone()))
            .collect::<Vec<_>>()
            != before
        {
            return Err("Recorder changed live scene playback or placement".into());
        }
        results.push(serde_json::json!({"path":path,"fps":fps,"transparent":transparent,"duration":duration,
            "frames":crate::recorder::frame_count(duration,fps)?,"width":options.width,"height":options.height}));
        booth.capture_to(
            &directory.join(format!("photo-{index}.png")),
            options.width,
            options.height,
        )?;
    }
    let options = Options {
        width: 320,
        height: 180,
        fps: 20,
        colors: 128,
        dither: true,
    };
    recorder.start(booth, options, directory)?;
    recorder.tick();
    recorder.cancel();
    let start = std::time::Instant::now();
    loop {
        if start.elapsed().as_secs() > 10 {
            return Err("Cancel timed out".into());
        }
        if let Some(result) = recorder.tick() {
            if result.is_ok() {
                return Err("Cancelled job produced a GIF".into());
            }
            break;
        }
        next_frame().await;
    }
    // Dropping the owner during capture must join the worker and clean its job.
    {
        let mut closing = Recorder::default();
        closing.start(booth, options, directory)?;
        closing.tick();
    }
    booth.characters[0].animation.tracks[0].speed = 0.0;
    if recorder.start(booth, options, directory).is_ok() {
        return Err("Zero-speed track accepted".into());
    }
    booth.characters[0].restore(&original, placement)?;
    let before = booth.capture_pixels(320, 180)?;
    gui::app::studio_shot(booth, font, bold).await?;
    if before != booth.capture_pixels(320, 180)? {
        return Err("GUI changed the scene capture".into());
    }
    let pet_category = booth.characters[0]
        .wardrobe()
        .equipment_catalog
        .categories
        .iter()
        .position(|c| matches!(c.kind, crate::equipment::CategoryKind::Pet))
        .ok_or("Missing pet category")?;
    booth.characters[0].choose_equipment(pet_category, 1)?;
    booth.characters[0].level = 999;
    let catalog = booth.characters[0].wardrobe().equipment_catalog.clone();
    let emote_category = catalog
        .categories
        .iter()
        .position(|c| matches!(c.kind, crate::equipment::CategoryKind::Emote))
        .ok_or("Missing emote category")?;
    let gem = catalog.categories[emote_category]
        .entries
        .iter()
        .position(|e| e.id.to_lowercase().contains("gem"))
        .ok_or("Missing gem emote")?;
    booth.characters[0].use_emote(&catalog.categories[emote_category].entries[gem].id)?;
    booth.characters[0].animation.paused = false;
    booth.update(0.75);
    booth.characters[0].animation.paused = true;
    let baseline = booth.capture_pixels(320, 180)?;
    for option in 0..3 {
        booth.render_options = crate::booth::RenderOptions::default();
        match option {
            0 => booth.render_options.shadows = false,
            1 => booth.render_options.pets = false,
            _ => booth.render_options.gems = false,
        }
        if booth.capture_pixels(320, 180)? == baseline {
            return Err(format!("Render toggle {option} did not change pixels"));
        }
    }
    booth.render_options = crate::booth::RenderOptions::default();
    gui::app::studio_shot(booth, font, bold).await?;
    get_screen_data().export_png(directory.join("gui-dark.png").to_str().unwrap());
    next_frame().await;
    std::fs::write(
        directory.join("recordings.json"),
        serde_json::to_vec(&results).unwrap(),
    )
    .map_err(|e| e.to_string())?;
    tracing::info!(
        "Recorder GPU/ffmpeg verification passed: {}",
        directory.display()
    );
    Ok(())
}

pub async fn run(
    booth: &mut Booth,
    directory: &Path,
    font: &Font,
    bold: &Font,
) -> Result<(), String> {
    std::fs::create_dir_all(directory).map_err(|e| e.to_string())?;
    booth.save_directory = directory.join("save");
    // Separate animals/equipment, mirrored pets, umbrella remaps, GEM animation.
    let catalog = booth.characters[0].wardrobe().equipment_catalog.clone();
    let ak = catalog
        .categories
        .iter()
        .position(|c| c.label == "Weapon-AK47")
        .ok_or("AK47 category missing")?;
    booth.characters[0].choose_equipment(ak, 2)?;
    booth.characters[0].use_weapon(Some("GunAK"))?;
    let pet = catalog
        .categories
        .iter()
        .position(|c| matches!(c.kind, crate::equipment::CategoryKind::Pet))
        .unwrap();
    let umbrella = catalog
        .categories
        .iter()
        .position(|c| matches!(c.kind, crate::equipment::CategoryKind::Umbrella))
        .unwrap();
    let emote = catalog
        .categories
        .iter()
        .position(|c| matches!(c.kind, crate::equipment::CategoryKind::Emote))
        .unwrap();
    booth.characters[0].choose_equipment(pet, 1)?;
    booth.characters[0].placement.position = [-3.0, -3.0];
    booth.characters[0].placement.height = -3.0;
    booth.characters[0].placement.color = [0.8, 1.0, 0.7, 1.0];
    booth.add()?;
    booth.characters[1].choose(None, 100);
    booth.characters[1].choose_equipment(umbrella, 12)?;
    booth.characters[1].set_action(Action::Umbrella);
    booth.characters[1].placement.position = [0.0, -1.5];
    booth.characters[1].placement.height = -1.5;
    booth.characters[1].placement.face_right = false;
    booth.characters[1].placement.pet_face_right = false;
    booth.add()?;
    booth.characters[2].choose(None, 300);
    let gem = catalog.categories[emote]
        .entries
        .iter()
        .position(|e| e.id.to_lowercase().contains("gem"))
        .ok_or("Gem emote missing")?;
    booth.characters[2].choose_equipment(emote, gem)?;
    booth.characters[2].use_emote(&catalog.categories[emote].entries[gem].id)?;
    booth.characters[2].level = 999;
    booth.characters[2].placement.position = [3.0, -3.0];
    booth.characters[2].placement.height = -3.0;
    booth.characters[2].placement.pet_reference = ReferenceFrame::World;
    booth.characters[2].placement.pet_position = [4.6, -3.5];
    for _ in 0..45 {
        booth.update(1.0 / 60.0);
    }
    for c in &mut booth.characters {
        c.animation.paused = true;
    }
    // Editing a separate Preview must change configuration, never the booth's
    // held weapon/emote, action, transforms or unrelated track progress.
    let before_preview = booth.characters[0].data();
    let placement_before_preview = booth.characters[0].placement.clone();
    // Preview must ignore every scene-only property, not just mirror state.
    let original_placement = booth.characters[0].placement.clone();
    booth.characters[0].placement.face_right = false;
    booth.characters[0].placement.pet_face_right = false;
    booth.characters[0].placement.rotation = 37.0;
    booth.characters[0].placement.target_angle = 62.0;
    booth.characters[0].placement.scale = 2.4;
    booth.characters[0].placement.color = [0.2, 0.4, 0.7, 0.3];
    booth.characters[0].placement.pet_reference = ReferenceFrame::World;
    booth.characters[0].placement.pet_position = [8.0, 9.0];
    let mut preview = booth.characters[0].preview_copy()?;
    let expected_placement = crate::model::Placement {
        character_id: preview.id.clone(),
        ..Default::default()
    };
    if preview.placement != expected_placement
        || preview.animation.action != Action::Idle
        || preview.animation.paused
        || preview
            .animation
            .tracks
            .iter()
            .any(|track| track.time != 0.0 || track.speed != 1.0)
    {
        return Err("Preview inherited scene transforms, tint, pet placement or playback".into());
    }
    booth.characters[0].placement = original_placement;
    let pistol = catalog
        .categories
        .iter()
        .position(|c| c.label == "Weapon-Pistol")
        .ok_or("Pistol category missing")?;
    preview.choose_equipment(pistol, 1)?;
    preview.preview_category(pistol);
    preview.choose_equipment(emote, gem)?;
    preview.preview_category(emote);
    if preview.data().equipment.weapon.as_deref() != Some("GunPistol")
        || preview.animation.action != Action::Emote
    {
        return Err("Preview did not try configured equipment".into());
    }
    booth.characters[0].apply_preview(&preview)?;
    let applied = booth.characters[0].data();
    if applied.equipment.weapon != before_preview.equipment.weapon
        || applied.equipment.emote != before_preview.equipment.emote
        || applied.animation != before_preview.animation
        || booth.characters[0].placement != placement_before_preview
        || applied.equipment.loadout.as_ref().map(|l| l.emote.as_str())
            != Some(catalog.categories[emote].entries[gem].id.as_str())
    {
        return Err("Preview changed booth selection or progress".into());
    }
    // Reopening Preview, duplication and saves retain all per-gun choices.
    if booth.characters[0].duplicate()?.data().equipment != applied.equipment {
        return Err("Duplicated character lost configured or actual equipment".into());
    }
    // Explicit booth selection changes only the relevant runtime tracks.
    let run_time = booth.characters[0].animation.tracks[0].clone();
    booth.characters[0].use_weapon(Some("GunPistol"))?;
    if booth.characters[0].animation.tracks[0] != run_time {
        return Err("Booth weapon selection reset unrelated track".into());
    }
    booth.characters[0].use_weapon(Some("GunAK"))?;
    booth.capture_to(&directory.join("restore-before.png"), 1280, 720)?;
    booth.save()?;
    let before: Vec<_> = booth.characters.iter().map(|c| c.data()).collect();
    let placements: Vec<_> = booth
        .characters
        .iter()
        .map(|c| c.placement.clone())
        .collect();
    booth.load()?;
    if booth
        .characters
        .iter()
        .map(|c| c.data())
        .collect::<Vec<_>>()
        != before
    {
        return Err("Runtime character restore mismatch".into());
    }
    if booth
        .characters
        .iter()
        .map(|c| c.placement.clone())
        .collect::<Vec<_>>()
        != placements
    {
        return Err("Runtime placement restore mismatch".into());
    }
    booth.capture_to(&directory.join("restore-after.png"), 1280, 720)?;
    let before_image = image::open(directory.join("restore-before.png"))
        .map_err(|e| e.to_string())?
        .into_rgba8();
    let after_image = image::open(directory.join("restore-after.png"))
        .map_err(|e| e.to_string())?
        .into_rgba8();
    if before_image != after_image {
        return Err("Paused save/load changed rendered pixels".into());
    }
    // A semantically invalid save must leave every live entity untouched.
    let (mut invalid, scene) = crate::persistence::load(&booth.save_directory)?;
    invalid.characters[0].animation.tracks[0].token = "missing/animation".into();
    let invalid_directory = directory.join("invalid-save");
    crate::persistence::save(&invalid_directory, &invalid, &scene)?;
    booth.save_directory = invalid_directory;
    if booth.load().is_ok()
        || booth
            .characters
            .iter()
            .map(|c| c.data())
            .collect::<Vec<_>>()
            != before
    {
        return Err("Failed load did not preserve live scene".into());
    }
    booth.save_directory = directory.join("save");
    for index in 0..booth.backgrounds.len() {
        booth.switch_background(index);
        booth.capture_to(&directory.join(format!("scene-{index}.png")), 1280, 720)?;
    }
    booth.switch_background(0);
    booth.transparent = true;
    booth.watermark = Watermark::Left;
    booth.capture_to(&directory.join("transparent.png"), 1280, 720)?;
    booth.switch_background(1);
    booth.watermark = Watermark::Right;
    booth.render(1280, 720, false)?;
    gui::app::verify(booth, directory, font, bold).await?;
    // Keep a hidden resource owner when empty, then recreate a fresh identity.
    while booth.active_count() > 0 {
        booth.remove();
    }
    booth.save_directory = directory.join("empty-save");
    booth.save()?;
    booth.add_or_restore()?;
    booth.load()?;
    if booth.active_count() != 0 || booth.selected.is_some() {
        return Err("Empty scene did not restore".into());
    }
    let hidden_id = booth.characters[0].id.clone();
    booth.add_or_restore()?;
    if booth.active_count() != 1 || booth.characters[0].id == hidden_id {
        return Err("Adding to empty scene did not create independent identity".into());
    }
    next_frame().await;
    Ok(())
}

pub(crate) fn screen(directory: &Path, name: &str) -> Result<(), String> {
    set_default_camera();
    unsafe {
        get_internal_gl().flush();
    }
    get_screen_data().export_png(
        directory
            .join(format!("{name}.png"))
            .to_str()
            .ok_or("Invalid path")?,
    );
    Ok(())
}

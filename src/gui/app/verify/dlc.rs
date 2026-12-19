//! Opt-in desktop smoke check. Render all installed pieces, including the
//! external umbrella path, so mismatched meshes can be reviewed side by side.
use super::*;
use crate::{
    equipment::CategoryKind,
    model::{Action, AnimationData, EquipmentData, LoadoutData, Watermark},
};

pub(crate) async fn verify_dlc(
    b: &mut Booth,
    dir: &Path,
    font: &Font,
    bold: &Font,
) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut app = App::new(b, Preferences::default());
    // Only exercise writes in an empty scratch working directory with a
    // supplied fixture. Never remove an existing user's installation.
    if !Path::new(crate::dlc::ROOT)
        .try_exists()
        .map_err(|e| e.to_string())?
        && Path::new("fixture.zip").is_file()
    {
        round_trip(&mut app, b).await?;
    }
    let w = b.characters[0].wardrobe();
    if !w.library.errors.is_empty() || w.library.installed.is_empty() {
        return Err(format!("Expected installed DLC: {:?}", w.library.errors));
    }
    let mut ui = Loading::new()?;
    let fonts = fonts(font, bold)?;
    settings_shots(&mut app, b, dir, &mut ui, &fonts).await?;
    wardrobe_shots(&mut app, b, dir, &mut ui, &fonts).await?;
    b.watermark = Watermark::Hidden;
    b.switch_background(0);
    b.transparent = true;
    b.characters[0].placement.position[1] = -4.;
    b.characters[0].placement.height = -4.;
    b.characters[0].placement.scale = 1.65;
    panda_coat(b, dir)?;
    b.characters[0].use_weapon(None)?;
    motion(b, dir)?;
    outfits(b, dir)?;
    umbrellas(b, dir)
}

fn panda_coat(b: &mut Booth, dir: &Path) -> Result<(), String> {
    if !b.characters[0].wardrobe().items[1]
        .iter()
        .any(|i| i.inventory_id == "ClothesCottonPanda")
    {
        return Ok(());
    }
    let original = b.characters[0].data();
    let placement = b.characters[0].placement.clone();
    let mut fox = original.clone();
    fox.animal = "CharFox".into();
    fox.outfits = [
        "ClothesHalloweenWings",
        "ClothesCottonPanda",
        "GlassesSunglassesYellow",
        "HatKoiFish",
        "Beard_**Null**",
    ]
    .map(str::to_owned);
    fox.equipment = EquipmentData {
        weapon: Some("MeleeTulips".into()),
        emote: Some("EmoteThriller".into()),
        loadout: Some(LoadoutData {
            melee: Some("MeleeTulips".into()),
            emote: "EmoteDanceBasic".into(),
        }),
        ..Default::default()
    };
    for (name, action, time) in [
        ("idle", Action::Idle, 0.),
        ("saved-thriller", Action::Emote, 190.7837),
    ] {
        fox.animation = AnimationData::preset(action);
        fox.animation.paused = true;
        for track in &mut fox.animation.tracks {
            track.time = time;
        }
        if action == Action::Emote {
            fox.animation.tracks[0].current_clip = Some("idle/idle_emotes".into());
            fox.animation.tracks[1].current_clip = Some("emotes/emote_thriller".into());
        }
        b.characters[0].restore(&fox, placement.clone())?;
        let slots = b.characters[0].posed_slots(false);
        let order = |name| slots.iter().position(|s| s.name == name);
        let coat = order("costumes_body").ok_or("Missing panda coat body")?;
        for name in ["tail_base", "tail_extra", "torso"] {
            if !order(name).is_some_and(|i| i < coat) {
                return Err(format!("{name} must remain visible behind the coat"));
            }
        }
        let pixels = b.capture_pixels(640, 640)?;
        image::save_buffer(
            dir.join(format!("panda-coat-fox-{name}.png")),
            &pixels,
            640,
            640,
            image::ColorType::Rgba8,
        )
        .map_err(|e| e.to_string())?;
        // The entire torso is covered at these two poses. Removing it in a
        // second capture must not reveal a waist gap or change the tail.
        b.characters[0].omit_slots_for_capture(&["torso", "tummy"]);
        let isolated = b.capture_pixels(640, 640)?;
        if pixels.iter().zip(isolated).any(|(&a, b)| a.abs_diff(b) > 4) {
            return Err(format!("Fox torso shows through panda coat at {name}"));
        }
    }
    tracing::info!("Panda coat covers the fox torso without hiding its tail in idle and Thriller");
    b.characters[0].restore(&original, placement)
}

async fn round_trip(app: &mut App, b: &mut Booth) -> Result<(), String> {
    let original = b.characters[0].data();
    app.submit(b, Prompt::Dlc, "fixture.zip".into())?;
    finish_job(app, b).await?;
    let w = b.characters[0].wardrobe();
    if w.library.installed.len() != 1 {
        return Err("Expected one test package".into());
    }
    let hat = w.items[3]
        .iter()
        .position(|i| i.icon.starts_with("DLC/"))
        .ok_or("Missing test hat")?;
    b.characters[0].choose(Some(3), hat);
    let saved = b.characters[0].data();
    if original.outfits == saved.outfits {
        return Err("No change after equipping test hat".into());
    }
    app.update(b, Msg::Dialog(Modal::Settings(Page::Dlc(Some(0)))), 0.)?;
    app.update(b, Msg::RemoveDlc(0), 0.)?;
    finish_job(app, b).await?;
    if !b.characters[0].wardrobe().library.installed.is_empty()
        || b.characters[0].data().outfits != original.outfits
    {
        return Err("Stale wardrobe after uninstall".into());
    }
    app.submit(b, Prompt::Dlc, "fixture.zip".into())?;
    finish_job(app, b).await?;
    let placement = b.characters[0].placement.clone();
    b.characters[0].restore(&saved, placement.clone())?;
    b.characters[0].restore(&original, placement)?;
    tracing::info!("DLC import, equip, remove, reinstall and restore passed");
    Ok(())
}

async fn settings_shots(
    app: &mut App,
    b: &mut Booth,
    dir: &Path,
    ui: &mut Loading,
    fonts: &[Font; 4],
) -> Result<(), String> {
    for (name, remove, locale) in [
        ("settings-dlc", None, "schinese"),
        ("settings-dlc-en", None, "english"),
        ("confirm-dlc", Some(0), "schinese"),
    ] {
        app.prefs.language = locale.into();
        app.apply_preferences(b);
        app.update(b, Msg::Dialog(Modal::Settings(Page::Dlc(remove))), 0.)?;
        for _ in 0..30 {
            next_frame().await;
            let f = app.frame(b, layout::size(), None);
            app.render(b, ui, &f, fonts.each_ref())?;
        }
        crate::verification::screen(dir, name)?;
    }
    app.update(b, Msg::Back, 0.)?;
    if app.modal != Modal::Settings(Page::Dlc(None)) {
        return Err("Cancel must return to DLC settings".into());
    }
    let top = app.frame(b, layout::size(), None);
    if let Some(&scroll) = top.scroll.iter().find(|s| s.id == List::Dlc) {
        let last = b.characters[0].wardrobe().library.installed.len() - 1;
        let remove = Msg::Dialog(Modal::Settings(Page::Dlc(Some(last))));
        app.offsets.shift(scroll, scroll.max, false);
        app.offsets.tick(1.);
        let bottom = app.frame(b, layout::size(), None);
        let import = |f: &Frame| {
            f.hits
                .iter()
                .find(|h| h.msg == Msg::Prompt(Prompt::Dlc))
                .map(|h| h.rect)
        };
        if import(&top) != import(&bottom) || !bottom.hits.iter().any(|h| h.msg == remove) {
            return Err("DLC scroll moved the import button or hid the last package".into());
        }
        next_frame().await;
        app.render(b, ui, &bottom, fonts.each_ref())?;
        crate::verification::screen(dir, "settings-dlc-bottom")?;
        app.update(b, remove, 0.)?;
        let dialog = app.frame(b, layout::size(), None);
        if !dialog.scroll.is_empty() || !dialog.hits.iter().any(|h| h.msg == Msg::RemoveDlc(last)) {
            return Err("Incorrect removal target after scrolling".into());
        }
        app.update(b, Msg::Back, 0.)?;
        if app.offsets.get(List::Dlc) != scroll.max {
            return Err("Lost DLC scroll position on cancel".into());
        }
    }
    app.update(b, Msg::Back, 0.)?;
    Ok(())
}

async fn wardrobe_shots(
    app: &mut App,
    b: &mut Booth,
    dir: &Path,
    ui: &mut Loading,
    fonts: &[Font; 4],
) -> Result<(), String> {
    let catalog = &b.characters[0].wardrobe().equipment_catalog;
    let umbrella = catalog
        .categories
        .iter()
        .position(|c| matches!(c.kind, CategoryKind::Umbrella))
        .ok_or("No umbrellas")?;
    let tulip = catalog.categories[0]
        .entries
        .iter()
        .position(|e| e.id == "MeleeTulips")
        .ok_or("Missing tulips")?;
    b.selected = Some(0);
    app.update(b, Msg::Dress, 0.)?;
    let mut shots = vec![
        ("wardrobe-clothes", 2, 1),
        ("wardrobe-weapons", 6, tulip),
        ("wardrobe-other", umbrella + 6, 1),
    ];
    if let Some(i) = b.characters[0].wardrobe().items[1]
        .iter()
        .position(|i| i.inventory_id == "ClothesOneyear")
    {
        shots.push(("wardrobe-anniversary-ja", 2, i));
    }
    for (name, tab, item) in shots {
        while let Screen::Wardrobe(s) = &mut app.screen
            && !s.ready()
        {
            next_frame().await;
            s.tick(0.04)?;
        }
        app.update(b, Msg::Category(tab), 0.)?;
        if name == "wardrobe-anniversary-ja" {
            app.prefs.language = "japanese".into();
            app.apply_preferences(b);
            if let Screen::Wardrobe(s) = &mut app.screen {
                s.set_language("japanese");
                s.find("周年記念衣装".into());
            }
            if !app
                .frame(b, layout::size(), None)
                .hits
                .iter()
                .any(|h| h.msg == Msg::Item(item))
            {
                return Err("Japanese wardrobe search missed anniversary outfit".into());
            }
            app.update(b, Msg::Item(item), 0.)?;
        }
        for _ in 0..30 {
            next_frame().await;
            let mut f = app.frame(b, layout::size(), None);
            if let Screen::Wardrobe(s) = &mut app.screen {
                s.tick(0.04)?;
                f.paint
                    .drain(f.item_info.take().ok_or("Missing item details")?);
                s.info(&mut f, item);
            }
            app.render(b, ui, &f, fonts.each_ref())?;
        }
        crate::verification::screen(dir, name)?;
    }
    app.update(b, Msg::Back, 0.)?;
    Ok(())
}

fn motion(b: &mut Booth, dir: &Path) -> Result<(), String> {
    let original = b.characters[0].data();
    let placement = b.characters[0].placement.clone();
    for (id, clip) in [
        ("ClothesHanFu2021", "emotes/emote_SARturdaynight"),
        ("ClothesDressRedQueen", "emotes/emote_laugh"),
        ("ClothesPenguin", "emotes/emote_aerobics"),
        ("ClothesTigerBoy", "emotes/emote_aerobics"),
        ("ClothesTigerPlayer", "run/run"),
        ("ClothesSkating", "emotes/emote_aerobics"),
        ("ClothesSkiing", "emotes/emote_aerobics"),
        ("ClothesCoatWinter", "emotes/emote_aerobics"),
        ("ClothesMech", "emotes/emote_robot_dance"),
        ("ClothesMatchman", "emotes/emote_aerobics"),
        ("ClothesLittleRed", "crawl/crawl"),
        ("ClothesSnow", "emotes/emote_robot_dance"),
        ("ClothesYuji", "emotes/emote_robot_dance"),
        ("ClothesOneyear", "crawl/crawl"),
        ("ClothesDressPeachBlossom", "crawl/crawl"),
    ] {
        let Some(index) = b.characters[0].wardrobe().items[1]
            .iter()
            .position(|i| i.inventory_id == id)
        else {
            continue;
        };
        let mut pose = original.clone();
        pose.animation.tracks.truncate(1);
        pose.animation.tracks[0] = crate::model::TrackData {
            token: clip.into(),
            ..Default::default()
        };
        b.characters[0].restore(&pose, placement.clone())?;
        b.characters[0].choose(Some(1), index);
        for i in 0..5 {
            let t = b.characters[0].duration() * (i as f32 + 0.5) / 5.;
            b.characters[0].seek(t);
            b.capture_to(&dir.join(format!("motion-{id}-{i}.png")), 400, 400)?;
        }
    }
    b.characters[0].restore(&original, placement)
}

fn outfits(b: &mut Booth, dir: &Path) -> Result<(), String> {
    let items = b.characters[0].wardrobe().items.clone();
    for (category, list) in items.iter().enumerate() {
        for (i, item) in list
            .iter()
            .enumerate()
            .filter(|(_, i)| i.icon.starts_with("DLC/"))
        {
            b.characters[0].choose(Some(category), i);
            if b.characters[0].wardrobe().selected[category] != i {
                return Err(format!("Cannot equip {}", item.inventory_id));
            }
            b.capture_to(&dir.join(format!("{}.png", item.inventory_id)), 320, 320)?;
        }
        b.characters[0].choose(Some(category), 0);
    }
    Ok(())
}

fn umbrellas(b: &mut Booth, dir: &Path) -> Result<(), String> {
    let catalog = b.characters[0].wardrobe().equipment_catalog.clone();
    let category = catalog
        .categories
        .iter()
        .position(|c| matches!(c.kind, CategoryKind::Umbrella))
        .ok_or("No umbrellas")?;
    b.characters[0].placement.scale = 1.;
    b.characters[0].set_action(Action::Umbrella);
    for (i, item) in catalog
        .umbrellas
        .iter()
        .enumerate()
        .filter(|(_, i)| i.icon.starts_with("DLC/"))
    {
        b.characters[0].choose_equipment(category, i)?;
        b.update(0.1);
        b.capture_to(&dir.join(format!("{}.png", item.inventory_id)), 480, 480)?;
    }
    Ok(())
}

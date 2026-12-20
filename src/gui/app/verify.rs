use super::*;
use std::path::Path;
mod dlc;
pub(crate) use dlc::verify_dlc;

async fn finish_job(app: &mut App, b: &mut Booth) -> Result<(), String> {
    let start = Instant::now();
    while app.job.busy() {
        if start.elapsed().as_secs() > 60 {
            return Err("Project operation timed out".into());
        }
        app.tick(b)?;
        next_frame().await;
    }
    Ok(())
}
/// Run only in a clean scratch working directory with an assets link.
pub(crate) async fn verify_projects(b: &mut Booth) -> Result<(), String> {
    if Path::new(crate::project::ROOT)
        .try_exists()
        .map_err(|e| e.to_string())?
    {
        return Err("Use a clean verification directory".into());
    }
    let mut app = App::new(b, Preferences::default());
    app.refresh()?;
    finish_job(&mut app, b).await?;
    app.submit(b, Prompt::Create, "测试工程".to_owned())?;
    finish_job(&mut app, b).await?;
    let original = b.project_directory()?;
    if b.background != 0 || app.studio.mode != Mode::Actors {
        return Err("Unexpected new project defaults".into());
    }
    app.update(b, Msg::Scene(1), 0.)?;
    app.update(b, Msg::Mode(Mode::Capture), 0.)?;
    app.update(b, Msg::Add, 0.)?;
    app.studio.ratio = 7;
    app.submit(b, Prompt::Rename, "竖屏合影".to_owned())?;
    finish_job(&mut app, b).await?;
    let path = "exports/check.kanade-project.json";
    app.submit(b, Prompt::Export, path.into())?;
    finish_job(&mut app, b).await?;
    app.update(b, Msg::Delete, 0.)?;
    app.update(b, Msg::Discard, 0.)?;
    finish_job(&mut app, b).await?;
    if !matches!(app.screen, Screen::Hub) {
        return Err("Expected hub after discard".into());
    }
    app.update(b, Msg::Open, 0.)?;
    finish_job(&mut app, b).await?;
    if b.active_count() != 2
        || b.project_directory()? != original
        || app.studio.ratio != 7
        || b.background != 1
        || app.studio.mode != Mode::Capture
    {
        return Err("Reopened project mismatch".into());
    }
    app.update(b, Msg::SaveLeave, 0.)?;
    finish_job(&mut app, b).await?;
    app.submit(b, Prompt::Import, path.into())?;
    finish_job(&mut app, b).await?;
    if b.active_count() != 2
        || b.project_directory()? == original
        || app.studio.ratio != 7
        || b.background != 1
    {
        return Err("Import mismatch".into());
    }
    app.update(b, Msg::Photo, 0.)?;
    finish_job(&mut app, b).await?;
    tracing::info!(
        "Project creation, rename, export, discard, reopen, save, import and photo passed"
    );
    Ok(())
}

fn fonts(font: &Font, bold: &Font) -> Result<[Font; 4], String> {
    let load = |p: &str| {
        load_ttf_font_from_bytes(&std::fs::read(p).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())
    };
    Ok([
        font.clone(),
        bold.clone(),
        load(crate::assets::FONT_MULTILINGUAL)?,
        load(crate::assets::FONT_MULTILINGUAL_BOLD)?,
    ])
}
pub(crate) async fn studio_shot(b: &mut Booth, font: &Font, bold: &Font) -> Result<(), String> {
    let fonts = fonts(font, bold)?;
    let mut ui = Loading::new()?;
    let mut app = App::new(b, Preferences::default());
    app.screen = Screen::Studio;
    for _ in 0..8 {
        next_frame().await;
        let f = app.frame(b, layout::size(), None);
        app.render(b, &mut ui, &f, fonts.each_ref())?;
    }
    Ok(())
}
pub(crate) async fn verify(
    b: &mut Booth,
    directory: &Path,
    font: &Font,
    bold: &Font,
) -> Result<(), String> {
    let fonts = fonts(font, bold)?;
    let mut ui = Loading::new()?;
    verify_panel_blur(&mut ui, &fonts)?;
    let mut app = App::new(b, Preferences::default());
    app.hub.load(crate::project::list()?, None);
    for (width, height) in [
        (1280, 720),
        (1366, 768),
        (1500, 720),
        (1024, 768),
        (960, 768),
        (704, 768),
    ] {
        request_new_screen_size(width as f32, height as f32);
        for _ in 0..4 {
            next_frame().await;
        }
        tracing::info!(
            "Requested {width}x{height}, actual {}x{}, DPI {}",
            screen_width(),
            screen_height(),
            screen_dpi_scale()
        );
        for (name, modal) in [
            ("hub", Modal::Closed),
            ("hub-scroll", Modal::Closed),
            ("booth", Modal::Closed),
            ("backgrounds", Modal::Closed),
            ("portrait", Modal::Closed),
            ("settings", Modal::Settings(Page::General)),
            ("settings-scroll", Modal::Settings(Page::General)),
            ("settings-display", Modal::Settings(Page::Display)),
            ("settings-studio", Modal::Settings(Page::Studio)),
            ("settings-output", Modal::Settings(Page::Output)),
            ("settings-dlc", Modal::Settings(Page::Dlc(None))),
            ("project-menu", Modal::Project),
            ("exit-confirm", Modal::Leave),
            ("picker-weapons", Modal::Equipment),
            ("picker-emotes", Modal::Emote),
            ("preview-sword", Modal::Closed),
            ("preview-umbrella", Modal::Closed),
            ("preview-gem", Modal::Closed),
            ("preview-hats", Modal::Closed),
            ("preview-other", Modal::Closed),
            ("preview-summary", Modal::Outfit),
        ] {
            if width < 1280
                && !matches!(
                    name,
                    "picker-emotes" | "preview-sword" | "preview-gem" | "preview-umbrella"
                )
            {
                continue;
            }
            app.modal = modal;
            if modal == Modal::Emote {
                app.offsets.set(List::Gear, 0);
            }
            app.quitting = name == "exit-confirm";
            app.offsets.set(
                List::Settings,
                if name == "settings-scroll" { 113 } else { 0 },
            );
            app.screen = Screen::Studio;
            app.studio.mode = match name {
                "portrait" => Mode::Capture,
                "backgrounds" => Mode::Background,
                _ => Mode::Actors,
            };
            app.studio.folds = Default::default();
            if name == "booth" && width == 1280 {
                app.studio.section = Section::Motion;
            }
            app.studio.ratio = if name == "portrait" { 7 } else { 0 };
            app.studio.format = Format::Gif;
            if name.starts_with("hub") {
                app.screen = Screen::Hub;
                let scroll = name == "hub-scroll";
                app.offsets
                    .set(List::Projects, if scroll { 132 } else { 0 });
                if let Library::Ready(items) = &app.hub.library {
                    app.hub.index = if scroll { 3.min(items.len() - 1) } else { 0 };
                }
            }
            if name.starts_with("preview") {
                b.selected = Some(if name.ends_with("gem") { 2 } else { 1 });
                b.draw_preview()?;
                app.update(b, Msg::Dress, 0.)?;
            }
            let equipment = if matches!(name, "preview-sword" | "preview-umbrella") {
                let catalog = &b
                    .selected()
                    .ok_or("Missing equipment preview animal")?
                    .wardrobe()
                    .equipment_catalog;
                let pair = if name == "preview-sword" {
                    catalog
                        .categories
                        .iter()
                        .enumerate()
                        .find_map(|(category, c)| {
                            c.entries
                                .iter()
                                .position(|e| e.id == "MeleeKatana")
                                .map(|item| (category + 6, item))
                        })
                        .ok_or("Missing katana")?
                } else {
                    let category = catalog
                        .categories
                        .iter()
                        .position(|c| matches!(c.kind, crate::equipment::CategoryKind::Umbrella))
                        .ok_or("Missing umbrella category")?;
                    (category + 6, 12)
                };
                Some(pair)
            } else {
                None
            };
            for step in 0..if name == "preview-hats" { 76 } else { 36 } {
                next_frame().await;
                if modal == Modal::Emote && step == 20 {
                    app.update(b, Msg::Cycle(1), 0.)?;
                }
                if name == "preview-other" && step == 8 {
                    let frame = app.frame(b, layout::size(), None);
                    let other = frame
                        .hits
                        .iter()
                        .rev()
                        .find(|h| matches!(h.msg, Msg::Group(_)))
                        .ok_or("Missing wardrobe group")?
                        .msg;
                    app.update(b, other, 0.)?;
                }
                if name == "preview-other" && step == 3 {
                    app.update(b, Msg::Room(false), 0.)?;
                }
                if let Screen::Wardrobe(s) = &mut app.screen {
                    s.tick(0.04)?;
                    if let Some((category, item)) = equipment {
                        if step == 8 {
                            s.edit(b, Msg::Category(category), &mut app.offsets)?;
                        } else if step == 16 {
                            s.edit(b, Msg::Item(item), &mut app.offsets)?;
                        }
                    }
                    if step == 8 && name == "preview-hats" {
                        s.edit(b, Msg::Category(4), &mut app.offsets)?;
                        app.offsets.set(List::Items, 43);
                    }
                    if name == "preview-hats" && matches!(step, 36 | 56) {
                        s.edit(b, Msg::Room(step == 36), &mut app.offsets)?;
                        if step == 56 {
                            app.offsets.set(List::Items, 43);
                        }
                    }
                }
                let mut f = app.frame(b, layout::size(), None);
                app.motion.navigate(&mut f, &app.studio, &app.screen, 0.04);
                app.motion.update(&mut f, 0.04);
                if modal == Modal::Emote && matches!(step, 18 | 34) {
                    let index = if step == 18 { 0 } else { 11 };
                    let hit = f
                        .hits
                        .iter()
                        .find(|h| h.msg == Msg::Gear(index))
                        .ok_or("Missing emote wedge")?;
                    let pos = hit.rect.center();
                    if !hit.contains(pos) || f.hits.iter().any(|h| h.msg == Msg::UseConfigured) {
                        return Err("Incorrect emote wheel hit targets".into());
                    }
                    feedback::pointer(&mut f, &app.screen, pos, None);
                    let wheel = f.emote_wheel.as_ref().ok_or("Missing emote feedback")?;
                    let w = b
                        .selected()
                        .ok_or("Missing emote picker animal")?
                        .wardrobe();
                    let expected = w.display_name(&w.equipment_catalog.emotes[index].id);
                    if !matches!(&f.paint[wheel.caption].1, Paint::Text(name, ..) if *name == expected)
                        || f.paint.iter().filter(|(_, p)| matches!(p, Paint::Image(key, c, ..) if key == EMOTE_HOVER && c.a > 0.)).count() != 1 {
                        return Err("Incorrect localized emote hover feedback".into());
                    }
                }
                if (name, step) == ("preview-gem", 13)
                    || (name, step) == ("preview-gem", 29)
                    || (name, step) == ("preview-hats", 34)
                {
                    let pos = f
                        .hits
                        .iter()
                        .find(|h| matches!(h.msg, Msg::Item(_) | Msg::Species(_)) && h.rect.h > 70.)
                        .ok_or("Missing preview tile")?
                        .rect
                        .center();
                    feedback::pointer(&mut f, &app.screen, pos, None);
                }
                app.render(b, &mut ui, &f, fonts.each_ref())?;
                if (name, step) == ("preview-gem", 13) {
                    crate::verification::screen(directory, &format!("species-{width}x{height}"))?;
                    app.update(b, Msg::Species(0), 0.)?;
                }
                if (name, step) == ("preview-gem", 29) {
                    if f.hits.iter().any(|h| matches!(h.msg, Msg::Room(_)))
                        || !f.hits.iter().any(|h| matches!(h.msg, Msg::Item(_)))
                    {
                        return Err("Incorrect lab detail navigation".into());
                    }
                    crate::verification::screen(directory, &format!("breeds-{width}x{height}"))?;
                    app.update(b, Msg::Back, 0.)?;
                }
                if name == "booth" && width == 1280 && step == 34 {
                    crate::verification::screen(directory, "booth-actions-1280x720")?;
                }
                if name == "booth" && width == 1280 && step == 35 {
                    crate::verification::screen(directory, "booth-panels-open-1280x720")?;
                    if !f.hits.iter().any(|h| h.msg == Msg::TogglePanel(false))
                        || !f.hits.iter().any(|h| h.msg == Msg::TogglePanel(true))
                    {
                        return Err("Missing side panel toggle controls".into());
                    }
                    for fold in &mut app.studio.folds {
                        fold.toggle();
                        fold.tick(0.056);
                        fold.toggle(); // A repeated click must not reverse the motion.
                    }
                    let moving = app.frame(b, layout::size(), None);
                    if moving
                        .hits
                        .iter()
                        .any(|h| matches!(h.msg, Msg::TogglePanel(_)))
                    {
                        return Err("Panel toggle active during motion".into());
                    }
                    app.render(b, &mut ui, &moving, fonts.each_ref())?;
                    crate::verification::screen(directory, "booth-panels-moving-1280x720")?;
                    for fold in &mut app.studio.folds {
                        fold.tick(0.25);
                    }
                    let collapsed = app.frame(b, layout::size(), None);
                    if let Some(blocker) = collapsed.hits.iter().find(|h| {
                        matches!(
                            h.msg,
                            Msg::Actor(_) | Msg::Add | Msg::Dress | Msg::Adjust(_)
                        ) && h.rect.x >= 0.
                            && h.rect.x <= layout::size().x
                    }) {
                        return Err(format!(
                            "Collapsed side panel hit remains at {:?}",
                            blocker.rect
                        ));
                    }
                    app.render(b, &mut ui, &collapsed, fonts.each_ref())?;
                    crate::verification::screen(directory, "booth-panels-collapsed-1280x720")?;
                    app.close_requested = true;
                    app.handle(b, &collapsed)?;
                    app.modal = Modal::Leave;
                    app.quitting = true;
                    let leave = app.frame(b, layout::size(), None);
                    if app.modal != Modal::Leave
                        || leave.overlay != collapsed.paint.len()
                        || leave
                            .hits
                            .iter()
                            .any(|h| matches!(h.msg, Msg::TogglePanel(_)))
                    {
                        return Err(
                            "Exit confirmation changed the collapsed backdrop or leaked hits"
                                .into(),
                        );
                    }
                    app.render(b, &mut ui, &leave, fonts.each_ref())?;
                    crate::verification::screen(directory, "booth-panels-exit-1280x720")?;
                    app.update(b, Msg::Back, 0.)?;
                    let resumed = app.frame(b, layout::size(), None);
                    if ![false, true]
                        .into_iter()
                        .all(|side| resumed.hits.iter().any(|h| h.msg == Msg::TogglePanel(side)))
                    {
                        return Err("Cancel did not restore collapsed arrows".into());
                    }
                    for fold in &mut app.studio.folds {
                        fold.toggle();
                        fold.tick(0.3);
                    }
                    let reopened = app.frame(b, layout::size(), None);
                    if ![Msg::Add, Msg::Dress]
                        .iter()
                        .all(|msg| reopened.hits.iter().any(|h| h.msg == *msg))
                    {
                        return Err("Panels did not reopen".into());
                    }
                    if std::env::var_os("ROYALE_VERIFY_PANELS_ONLY").is_some() {
                        return Ok(());
                    }
                }
                if modal == Modal::Emote && matches!(step, 18 | 34) {
                    let page = if step == 18 { 1 } else { 2 };
                    crate::verification::screen(
                        directory,
                        &format!("emote-hover-page{page}-{width}x{height}"),
                    )?;
                }
                if name == "preview-hats" && matches!(step, 10 | 34 | 38) {
                    let shot = match step {
                        10 => "slide",
                        38 => "reverse",
                        _ => "hover",
                    };
                    crate::verification::screen(directory, &format!("{shot}-{width}x{height}"))?;
                }
            }
            crate::verification::screen(directory, &format!("{name}-{width}x{height}"))?;
        }
    }
    Ok(())
}

fn verify_panel_blur(ui: &mut Loading, fonts: &[Font; 4]) -> Result<(), String> {
    let size = layout::size();
    let mut f = Frame::new(size);
    for (i, shape) in [Shape::Panel, Shape::Settings].into_iter().enumerate() {
        f.shape(
            Rect::new(80., 50. + i as f32 * 48., 180., 46.),
            shape,
            GLASS,
        );
    }
    let area = Rect::new(120., 144., 140., 56.);
    let window = f.list(List::Dlc, area, 1, 200., 1, &Offsets::default());
    f.shape(Rect::new(80., 146., 180., 46.), Shape::Card, GLASS);
    f.shape(Rect::new(80., 184., 70., 32.), Shape::Button, RED);
    f.end_list(window);
    let render = |ui: &mut Loading, low_performance| {
        ui.renderer.set_low_performance(low_performance);
        layout::begin_frame();
        clear_background(BLACK);
        layout::begin();
        draw_rectangle(0., 0., 200., 300., WHITE);
        ui.renderer.draw(&f, fonts.each_ref(), None);
        layout::present_frame();
        get_screen_data()
    };
    let clear = render(ui, true);
    let blurred = render(ui, false);
    let pixel = |img: &Image, x: f32, y: f32| {
        let x = (x * f32::from(img.width) / size.x) as u32;
        let y = u32::from(img.height) - 1 - (y * f32::from(img.height) / size.y) as u32;
        img.get_pixel(x, y)
    };
    for y in [73., 121.] {
        let edge = |img| pixel(img, 198., y).r - pixel(img, 202., y).r;
        if edge(&clear) < 0.15 || edge(&blurred) >= edge(&clear) * 0.7 {
            return Err(format!("Panel did not soften the backdrop at y={y}"));
        }
    }
    for x in [198., 202.] {
        if (pixel(&blurred, x, 169.).r - pixel(&clear, x, 169.).r).abs() > 0.01 {
            return Err("List card unexpectedly blurs its backdrop".into());
        }
    }
    if pixel(&blurred, 131., 207.).g < 0.99
        || pixel(&blurred, 100., 197.).g < 0.99
        || pixel(&blurred, 110., 169.).r < 0.99
        || pixel(&blurred, 131., 188.).g > 0.75
    {
        return Err("List clipping did not contain the card and button".into());
    }
    Ok(())
}

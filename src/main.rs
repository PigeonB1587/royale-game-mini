#[cfg(target_os = "android")]
mod android;
#[cfg(any(target_os = "android", test))]
mod android_resources;
mod animation;
mod assets;
mod booth;
mod character;
mod dlc;
mod dlc_io;
mod equipment;
mod gui;
mod i18n;
mod logging;
mod model;
mod persistence;
mod preferences;
mod project;
mod psd;
mod recorder;
mod spine_renderer;
mod sprite_material;
mod startup;
mod verification;
mod wardrobe;

use macroquad::prelude::*;

fn window_conf() -> Conf {
    Conf {
        window_title: "royale-game-mini".to_owned(),
        window_width: 1280,
        window_height: 720,
        icon: assets::window_icon(),
        high_dpi: true,
        fullscreen: cfg!(target_os = "android"),
        // Miniquad passes this directly to EGL_SAMPLES. Some Android drivers
        // have no matching config for its default of 1.
        #[cfg(target_os = "android")]
        sample_count: 0,
        platform: miniquad::conf::Platform {
            swap_interval: Some(if preferences::Preferences::load().vsync {
                1
            } else {
                0
            }),
            ..Default::default()
        },
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    simulate_mouse_with_touch(true);
    #[cfg(target_os = "android")]
    android::prepare().await;
    let preferences = preferences::Preferences::load();
    // Present a lightweight frame before decoding UI masks and creating startup
    // textures, so the window enters its loading state before synchronous setup.
    set_default_camera();
    clear_background(color_u8!(198, 227, 255, 255));
    draw_text("Opening royale-game-mini", 24., 44., 24., DARKGRAY);
    next_frame().await;
    let loading = match startup::Loading::new() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("GUI startup failed: {e}");
            return;
        }
    };
    loading.frame(startup::Stage::Fonts).await;
    // Keep the guard alive so queued file logs are flushed on normal exit.
    let _log_guard = logging::init();
    tracing::info!("Starting royale-game-mini");
    tracing::info!(
        "Requested VSync: {} (driver/compositor may override)",
        preferences.vsync
    );
    let (mut booth, [font_regular, font_bold, multilingual, multilingual_bold]) = loop {
        match loading.load().await {
            Ok(loaded) => break loaded,
            Err(error) => {
                if std::env::args().any(|arg| {
                    matches!(
                        arg.as_str(),
                        "--verify-psd"
                            | "--verify-dlc"
                            | "--verify-recorder"
                            | "--verify-booth"
                            | "--verify-projects"
                    )
                }) {
                    panic!("{error}");
                }
                tracing::error!("Startup failed: {error}");
                while !is_key_pressed(KeyCode::R) {
                    if is_key_pressed(KeyCode::Escape) {
                        return;
                    }
                    loading.frame(startup::Stage::Failed).await;
                }
            }
        }
    };
    if std::env::args().any(|arg| arg == "--verify-projects") {
        gui::app::verify_projects(&mut booth)
            .await
            .expect("Project verification failed");
        return;
    }
    if let Some(directory) = std::env::args()
        .skip_while(|arg| arg != "--verify-dlc")
        .nth(1)
    {
        if let Err(error) = gui::app::verify_dlc(
            &mut booth,
            std::path::Path::new(&directory),
            &font_regular,
            &font_bold,
        )
        .await
        {
            tracing::error!("DLC verification failed: {error}");
            std::process::exit(1);
        }
        return;
    }
    if let Some(directory) = std::env::args()
        .skip_while(|arg| arg != "--verify-psd")
        .nth(1)
    {
        verification::psd(&mut booth, std::path::Path::new(&directory))
            .expect("PSD verification failed");
        return;
    }
    if let Some(directory) = std::env::args()
        .skip_while(|arg| arg != "--verify-recorder")
        .nth(1)
    {
        verification::recorder(
            &mut booth,
            std::path::Path::new(&directory),
            &font_regular,
            &font_bold,
        )
        .await
        .expect("Recorder verification failed");
        return;
    }
    if let Some(directory) = std::env::args()
        .skip_while(|arg| arg != "--verify-booth")
        .nth(1)
    {
        match verification::run(
            &mut booth,
            std::path::Path::new(&directory),
            &font_regular,
            &font_bold,
        )
        .await
        {
            Ok(()) => tracing::info!("Booth rendering verification passed: {directory}"),
            Err(error) => panic!("Booth rendering verification failed: {error}"),
        }
        return;
    }
    gui::app::run(
        booth,
        [&font_regular, &font_bold, &multilingual, &multilingual_bold],
        loading,
        preferences,
    )
    .await;
}

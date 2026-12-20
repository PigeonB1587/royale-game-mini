//! Keep the loading view responsive while preparing the first editor frame.
use crate::{
    assets,
    booth::Booth,
    character::{CHARACTERS, Character},
    gui::{
        layout,
        lobby::Lobby,
        render::{Renderer, label},
    },
};
use macroquad::prelude::*;
use std::{collections::BTreeSet, path::PathBuf, sync::mpsc, thread};

#[derive(Clone, Copy)]
pub enum Stage {
    Fonts,
    Character,
    Scene,
    Textures,
    Failed,
}

pub struct Loading {
    pub lobby: Lobby,
    bold: Option<Font>,
    pub renderer: Renderer,
}

impl Loading {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            renderer: Renderer::new()?,
            lobby: Lobby::new(),
            bold: load_ttf_font_from_bytes(assets::FONT_BOLD).ok(),
        })
    }

    pub async fn frame(&self, stage: Stage) {
        let status = match stage {
            Stage::Fonts | Stage::Character | Stage::Scene => "Opening royale-game-mini",
            Stage::Textures => "Opening Photo Booth",
            Stage::Failed => "Failed to start · R retry / Esc quit",
        };
        layout::begin_frame();
        self.lobby.draw();
        layout::begin();
        let center = layout::size() * 0.5;
        let width = (layout::size().x - 24.0).clamp(1.0, 320.0);
        let panel = Rect::new(center.x - width * 0.5, center.y - 94.0, width, 188.0);
        self.renderer.opening(panel);
        self.lobby.draw_fox(center - vec2(0.0, 18.0), 76.0);
        if let Some(font) = &self.bold {
            label(
                font,
                Rect::new(panel.x, center.y + 40.0, panel.w, 32.0),
                status,
                18,
                WHITE,
            );
        }
        layout::present_frame();
        next_frame().await;
    }

    async fn receive<T>(&self, receiver: &mpsc::Receiver<T>, stage: Stage) -> Result<T, String> {
        let start = std::time::Instant::now();
        loop {
            if matches!(stage, Stage::Textures) && is_quit_requested() {
                return Err("Closing during scene preparation".into());
            }
            if start.elapsed().as_secs() > 120 {
                return Err("Startup timed out".into());
            }
            match receiver.try_recv() {
                Ok(value) => return Ok(value),
                Err(mpsc::TryRecvError::Empty) => self.frame(stage).await,
                Err(mpsc::TryRecvError::Disconnected) => {
                    return Err("Startup worker stopped unexpectedly".into());
                }
            }
        }
    }

    pub async fn load(&self) -> Result<(Booth, [Font; 4]), String> {
        let (tx, rx) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("startup-character".into())
            .spawn(move || {
                crate::gui::style::warm();
                let _ = tx.send(Character::load(&CHARACTERS[0]));
            })
            .map_err(|e| e.to_string())?;
        let (font_tx, font_rx) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("startup-fonts".into())
            .spawn(move || {
                for path in [
                    assets::FONT_REGULAR,
                    assets::FONT_MULTILINGUAL,
                    assets::FONT_MULTILINGUAL_BOLD,
                ] {
                    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"));
                    if font_tx.send((path, bytes)).is_err() {
                        break;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        let mut fonts = Vec::with_capacity(3);
        for _ in 0..3 {
            let (path, bytes) = self.receive(&font_rx, Stage::Fonts).await?;
            fonts.push(load_ttf_font_from_bytes(&bytes?).map_err(|e| format!("{path}: {e}"))?);
            self.frame(Stage::Fonts).await;
        }
        let character = self.receive(&rx, Stage::Character).await??;
        tracing::info!(
            "Loaded {}; skin: {}; animation: {}",
            character.name(),
            character.skin_name(),
            character.animation_name()
        );
        self.frame(Stage::Scene).await;
        let booth = Booth::new(character)?;
        crate::gui::audio::init().await;
        let [regular, multilingual, multilingual_bold] =
            fonts.try_into().expect("three startup fonts");
        let bold = self
            .bold
            .clone()
            .ok_or("Cannot load embedded Rubik Bold font")?;
        Ok((booth, [regular, bold, multilingual, multilingual_bold]))
    }

    pub async fn prepare_scene(&self, booth: &mut Booth) -> bool {
        booth.update(0.0);
        let count = booth.active_count();
        let pets = booth.render_options.pets;
        let parts: Vec<_> = booth
            .characters
            .iter_mut()
            .take(count)
            .flat_map(|c| c.startup_renderables(pets))
            .collect();
        let sprites: BTreeSet<_> = booth
            .sprite_paths(false)
            .into_iter()
            .map(|path| (false, path))
            .collect();
        let mut spine = BTreeSet::new();
        // The booth keeps the controllers and their atlas pages alive until preloading finishes.
        unsafe {
            crate::spine_renderer::visit_pending(&parts, |path| {
                spine.insert((true, path.to_owned()));
                None
            });
        }
        let total = sprites.len() + spine.len();
        let (tx, rx) = mpsc::sync_channel(0);
        if let Err(error) = thread::Builder::new()
            .name("startup-textures".into())
            .spawn(move || {
                for (spine, path) in sprites.into_iter().chain(spine) {
                    let file = if spine {
                        PathBuf::from(&path)
                    } else {
                        assets::path(&path)
                    };
                    if tx.send((spine, path, assets::decode_png(file))).is_err() {
                        break;
                    }
                }
            })
        {
            tracing::warn!("Cannot start texture worker: {error}");
            return false;
        }
        for _ in 0..total {
            if is_quit_requested() {
                return true;
            }
            let (spine, path, image) = match self.receive(&rx, Stage::Textures).await {
                Ok(item) => item,
                Err(error) => {
                    tracing::warn!("{error}");
                    break;
                }
            };
            if spine {
                unsafe {
                    crate::spine_renderer::visit_pending(&parts, |page| {
                        (page == path).then_some(&image)
                    });
                }
            } else if let Err(error) = image.and_then(|image| booth.upload_sprite(path, &image)) {
                tracing::warn!("Cannot preload scene sprite: {error}");
            }
            self.frame(Stage::Textures).await;
        }
        is_quit_requested()
    }
}

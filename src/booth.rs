//! Booth coordinates, background sprites, independently sorted actors and capture.
use crate::{
    character::Character,
    model::{CharacterFile, FORMAT_VERSION, SceneFile, Watermark},
};
use glam::Mat4;
use macroquad::prelude::*;
use serde::Deserialize;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

pub const UNITY_SCALE: f32 = 5.0 / 67.5;

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Background {
    pub img: String,
    pub thumb: String,
    pub color: [f32; 3],
    #[serde(default)]
    pub go_solid_on_record: bool,
    #[serde(default)]
    pub transparency_option: bool,
    pub horizon_y: f32,
    pub horizon_mult: f32,
    pub horizon_bot_start: f32,
    #[serde(default)]
    pub layers: Vec<Layer>,
}
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layer {
    pub img: String,
    pub offset_x: f32,
    pub offset_y: f32,
    #[serde(default)]
    pub z_offset: f32,
}
#[derive(Clone, Deserialize, Debug)]
pub struct SpriteMeta {
    pub size: [u32; 2],
    pub pixels_per_unit: f32,
    pub pivot: [f32; 2],
    pub filter_mode: i32,
}
#[derive(Deserialize)]
struct SpriteFile {
    format_version: u32,
    sprites: HashMap<String, SpriteMeta>,
}

pub fn resource_path(path: &str) -> String {
    format!("{}.png", crate::assets::logical_key(path).to_lowercase())
}

// Keep logical keys separate from native paths, including when caching siblings.
fn sprite_metadata(
    metadata: &mut HashMap<String, SpriteMeta>,
    path: &str,
) -> Result<SpriteMeta, String> {
    let path = crate::assets::logical_key(path);
    if !metadata.contains_key(&path) {
        let (parent, _) = path.rsplit_once('/').ok_or("Missing sprite parent")?;
        let file: SpriteFile = serde_json::from_slice(
            &std::fs::read(crate::assets::path(Path::new(parent).join("sprites.json")))
                .map_err(|e| format!("{path}: {e}"))?,
        )
        .map_err(|e| e.to_string())?;
        if file.format_version != 1 {
            return Err("Unsupported sprite metadata".into());
        }
        for (name, meta) in file.sprites {
            metadata.insert(
                crate::assets::logical_key(&format!("{parent}/{name}")),
                meta,
            );
        }
    }
    metadata
        .get(&path)
        .cloned()
        .ok_or_else(|| format!("Missing metadata for {path}"))
}
pub fn perspective(background: &Background, y: f32) -> f32 {
    let start = (background.horizon_bot_start * 135.0 - 67.5) * UNITY_SCALE;
    let end = background.horizon_y * UNITY_SCALE;
    if (end - start).abs() < 0.00001 {
        return 1.0;
    }
    let t = ((y - start) / (end - start)).clamp(0.0, 1.0);
    (1.0 - background.horizon_mult * 0.85 * t).max(0.15)
}
/// Rectangle in a top-left pixel canvas from Unity's bottom-left sprite pivot.
pub fn sprite_rect(meta: &SpriteMeta, position: [f32; 2], scale: [f32; 2], size: Vec2) -> Rect {
    let pixels = canvas_pixels_per_unit(size);
    let width = meta.size[0] as f32 / meta.pixels_per_unit * scale[0].abs() * pixels;
    let height = meta.size[1] as f32 / meta.pixels_per_unit * scale[1].abs() * pixels;
    Rect::new(
        size.x * 0.5 + position[0] * pixels - width * meta.pivot[0],
        size.y * 0.5 - position[1] * pixels - height * (1.0 - meta.pivot[1]),
        width,
        height,
    )
}
// Match Unity's CameraOrthographicMatchWidth without stretching scene geometry.
fn camera_half_height(size: Vec2) -> f32 {
    5.0 * ((16.0 / 9.0) / (size.x / size.y)).min(1.0)
}
pub(crate) fn canvas_pixels_per_unit(size: Vec2) -> f32 {
    size.y / (2.0 * camera_half_height(size))
}
pub fn world_to_canvas(position: [f32; 2], size: Vec2) -> Vec2 {
    let pixels = canvas_pixels_per_unit(size);
    vec2(
        size.x * 0.5 + position[0] * pixels,
        size.y * 0.5 - position[1] * pixels,
    )
}
pub fn canvas_to_world(point: Vec2, size: Vec2) -> [f32; 2] {
    let units = canvas_pixels_per_unit(size).recip();
    [
        (point.x - size.x * 0.5) * units,
        (size.y * 0.5 - point.y) * units,
    ]
}

#[derive(Clone, Copy)]
pub struct RenderOptions {
    pub shadows: bool,
    pub pets: bool,
    pub gems: bool,
}
impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            shadows: true,
            pets: true,
            gems: true,
        }
    }
}
pub struct Booth {
    pub project: Option<crate::project::Project>,
    default_character: crate::model::CharacterData,
    pub render_options: RenderOptions,
    pub characters: Vec<Character>,
    pub selected: Option<usize>,
    pub backgrounds: Vec<Background>,
    pub background: usize,
    pub watermark: Watermark,
    pub transparent: bool,
    pub language: String,
    pub save_directory: PathBuf,
    sprites: HashMap<String, (Texture2D, SpriteMeta)>,
    metadata: HashMap<String, SpriteMeta>,
    sprite_material: Material,
    pub target: RenderTarget,
}
#[derive(Clone, Copy)]
enum DrawItem {
    Background,
    Shadow(usize),
    Layer(usize),
    Character(usize),
    Pet(usize),
    Gem(usize),
    Watermark,
}
impl Booth {
    pub fn recording_copy(&self) -> Result<Self, String> {
        let mut copy = Self::new(self.characters[0].duplicate()?)?;
        for c in self.characters.iter().skip(1) {
            copy.characters.push(c.duplicate()?);
        }
        copy.selected = self.selected;
        copy.background = self.background;
        copy.watermark = self.watermark;
        copy.transparent = self.transparent;
        copy.render_options = self.render_options;
        Ok(copy)
    }
    pub fn new(character: Character) -> Result<Self, String> {
        let backgrounds: Vec<Background> =
            serde_json::from_str(crate::assets::BOOTH_CONFIG).map_err(|e| e.to_string())?;
        let target = render_target(1280, 720);
        target.texture.set_filter(FilterMode::Linear);
        Ok(Self {
            project: None,
            default_character: character.data(),
            render_options: RenderOptions::default(),
            language: character.wardrobe().language.clone(),
            characters: vec![character],
            selected: Some(0),
            backgrounds,
            background: 1,
            watermark: Watermark::Right,
            transparent: false,
            save_directory: PathBuf::from("saves/default"),
            sprites: HashMap::new(),
            metadata: HashMap::new(),
            sprite_material: crate::sprite_material::load()?,
            target,
        })
    }
    pub fn selected(&self) -> Option<&Character> {
        self.selected.and_then(|i| self.characters.get(i))
    }
    pub fn selected_mut(&mut self) -> Option<&mut Character> {
        self.selected.and_then(|i| self.characters.get_mut(i))
    }
    pub fn draw_preview(&mut self) -> Result<(), String> {
        let Some(index) = self.selected else {
            return Ok(());
        };
        // Used by the rendering verifier; interactive Preview owns a separate entity.
        let path = format!(
            "booth/gems/gem_{}.png",
            (self.characters[index].level / 10).min(99)
        );
        if self.characters[index].gem(1.0).is_some() {
            self.load_sprite(&path)?;
        }
        let sprite = self.sprites.get(&path);
        let camera =
            crate::gui::layout::PreviewCamera::new(vec2(screen_width(), screen_height()), 0.);
        let gem = self.characters[index].draw_in_room(sprite.map(|(_, meta)| meta), camera, false);
        Self::draw_preview_gem(gem, sprite);
        Ok(())
    }
    pub fn draw_preview_entity(
        &mut self,
        character: &mut Character,
        camera: crate::gui::layout::PreviewCamera,
        lab: bool,
    ) -> Result<(), String> {
        let path = format!("booth/gems/gem_{}.png", (character.level / 10).min(99));
        if character.gem(1.0).is_some() {
            self.load_sprite(&path)?;
        }
        let sprite = self.sprites.get(&path);
        let gem = character.draw_in_room(sprite.map(|(_, meta)| meta), camera, lab);
        Self::draw_preview_gem(gem, sprite);
        Ok(())
    }
    fn draw_preview_gem(gem: Option<(Rect, f32)>, sprite: Option<&(Texture2D, SpriteMeta)>) {
        crate::gui::layout::begin();
        if let (Some((rect, alpha)), Some((texture, _))) = (gem, sprite) {
            draw_texture_ex(
                texture,
                rect.x,
                rect.y,
                Color::new(1.0, 1.0, 1.0, alpha),
                DrawTextureParams {
                    dest_size: Some(vec2(rect.w, rect.h)),
                    ..Default::default()
                },
            );
        }
    }
    pub fn add(&mut self) -> Result<(), String> {
        // The last entity is retained off-scene when empty, preserving shared asset ownership.
        let source = self
            .selected()
            .or_else(|| self.characters.first())
            .ok_or("No character template")?;
        let mut character = source.duplicate()?;
        let offset = self.characters.len() as f32 * 0.65;
        character.placement.position = [offset.min(5.0), -3.0];
        character.placement.height = -3.0;
        character.set_language(&self.language);
        self.characters.push(character);
        self.selected = Some(self.characters.len() - 1);
        Ok(())
    }
    pub fn remove(&mut self) {
        if let Some(i) = self.selected {
            if self.characters.len() == 1 {
                self.selected = None;
            } else {
                self.characters.remove(i);
                self.selected = Some(i.min(self.characters.len() - 1));
            }
        }
    }
    pub fn active_count(&self) -> usize {
        if self.selected.is_none() {
            0
        } else {
            self.characters.len()
        }
    }
    pub fn add_or_restore(&mut self) -> Result<(), String> {
        if self.selected.is_none() {
            // Replace removed state with a fresh independent entity and stable ID.
            let character = self.characters[0].duplicate()?;
            self.characters[0] = character;
            self.selected = Some(0);
            Ok(())
        } else {
            self.add()
        }
    }
    pub fn update(&mut self, dt: f32) {
        if self.selected.is_some() {
            for character in &mut self.characters {
                character.update(dt);
            }
        }
    }
    pub fn set_language(&mut self, language: String) {
        for character in &mut self.characters {
            character.set_language(&language);
        }
        self.language = language;
    }
    pub fn switch_background(&mut self, index: usize) {
        self.background = index.min(self.backgrounds.len() - 1);
        self.transparent &= self.backgrounds[self.background].transparency_option;
        // Keep only common sprites; previous backgrounds can be large.
        self.sprites.retain(|key, _| {
            key.starts_with("booth/gems/")
                || key == "booth/shadow.png"
                || key == "booth/watermark.png"
        });
    }
}
pub fn unpremultiply(bytes: &mut [u8]) {
    for pixel in bytes.as_chunks_mut::<4>().0 {
        let a = pixel[3] as u32;
        for c in &mut pixel[..3] {
            *c = (u32::from(*c) * 255 + a / 2)
                .checked_div(a)
                .unwrap_or(0)
                .min(255) as u8;
        }
    }
}

mod capture;
mod psd;
pub(crate) use psd::PsdMode;
mod render;
mod storage;
#[cfg(test)]
mod tests;

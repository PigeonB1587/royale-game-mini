use super::*;
use crate::psd::{Layer, Rect};
use rusty_spine::BlendMode;
use serde::Serialize;
use std::{
    fs,
    io::{BufWriter, Write},
};

#[derive(Clone, Copy)]
pub(crate) enum PsdMode {
    Stage,
    Adventure,
}

#[derive(Serialize)]
struct Part {
    layer: String,
    actor: String,
    bone: String,
    slot: String,
    stage: Rect,
    page: usize,
    atlas: Rect,
}

impl Booth {
    pub(crate) fn write_psd_export(
        &mut self,
        dir: &Path,
        w: u32,
        h: u32,
        mode: PsdMode,
    ) -> Result<(), String> {
        self.psd_snapshot(w, h, mode)?.write(dir)
    }
    pub(crate) fn psd_snapshot(
        &mut self,
        w: u32,
        h: u32,
        mode: PsdMode,
    ) -> Result<PsdSnapshot, String> {
        if w == 0 || h == 0 || w.max(h) > 2560 {
            return Err("Unsupported PSD canvas size".into());
        }
        let (bg, hide, clear) = self.prepare_render(true)?;
        let size = vec2(w as f32, h as f32);
        let view = Self::render_view(size);
        let composite = self.capture_pixels(w, h)?;
        let mut layers = Vec::new();
        let mut parts = Vec::new();
        if clear.a != 0.0 {
            self.begin_render(size, clear);
            layers.push(
                self.read_psd_layer("Backdrop color".into(), *b"norm", w, h)
                    .unwrap(),
            );
        }
        for item in self.draw_items(&bg, hide) {
            let name = match item {
                DrawItem::Background => format!("Background / {}", bg.img),
                DrawItem::Shadow(i) => format!("Role {} / Shadow", i + 1),
                DrawItem::Layer(i) => format!("Stage / {}", bg.layers[i].img),
                DrawItem::Character(i) => format!("Role {}", i + 1),
                DrawItem::Pet(i) => format!("Role {} / Pet", i + 1),
                DrawItem::Gem(i) => format!("Role {} / Gem", i + 1),
                DrawItem::Watermark => "Watermark".into(),
            };
            if matches!(mode, PsdMode::Adventure)
                && let DrawItem::Character(i) | DrawItem::Pet(i) = item
            {
                let pet = matches!(item, DrawItem::Pet(_));
                let c = &mut self.characters[i];
                let scale = perspective(&bg, c.placement.position[1]);
                let world = if pet {
                    let pos = c.pet_position(scale);
                    c.pet_matrix(pos, perspective(&bg, pos[1]))
                } else {
                    c.world_matrix(scale)
                };
                // Keep slots separate even when they share a bone: interleaved slots
                // must keep their original order for the pose to composite correctly.
                for mut slot in c.posed_slots(pet) {
                    let blend = match slot.mesh.blend_mode {
                        BlendMode::Normal => *b"norm",
                        BlendMode::Additive => *b"lddg",
                        BlendMode::Multiply => *b"mul ",
                        BlendMode::Screen => *b"scrn",
                    };
                    self.begin_render(size, BLANK);
                    self.characters[i].draw_isolated_slot(view, world, &mut slot, &self.target);
                    let label = format!("{name} / {} / {}", slot.bone, slot.name);
                    if let Some(layer) = self.read_psd_layer(label, blend, w, h) {
                        parts.push((layers.len(), name.clone(), slot.bone, slot.name));
                        layers.push(layer);
                    }
                }
            } else {
                self.begin_render(size, BLANK);
                self.draw_item(item, &bg, size, view);
                if let Some(layer) = self.read_psd_layer(name, *b"norm", w, h) {
                    layers.push(layer);
                }
            }
        }
        Ok(PsdSnapshot {
            w,
            h,
            mode,
            composite,
            layers,
            parts,
        })
    }
    fn read_psd_layer(&self, name: String, blend: [u8; 4], w: u32, h: u32) -> Option<Layer> {
        Self::end_render();
        let mut pixels = self.target.texture.get_texture_data().bytes;
        let stride = w as usize * 4;
        for y in 0..h as usize / 2 {
            let opposite = (h as usize - y - 1) * stride;
            let (first, last) = pixels.split_at_mut(opposite);
            first[y * stride..(y + 1) * stride].swap_with_slice(&mut last[..stride]);
        }
        let mut layer = Layer::crop(name, blend, w, h, &pixels)?;
        unpremultiply(&mut layer.rgba);
        Some(layer)
    }
}

pub(crate) struct PsdSnapshot {
    w: u32,
    h: u32,
    mode: PsdMode,
    composite: Vec<u8>,
    layers: Vec<Layer>,
    parts: Vec<(usize, String, String, String)>,
}
impl PsdSnapshot {
    pub fn publish(self, parent: &Path) -> Result<PathBuf, String> {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let id = crate::persistence::new_id();
        let work = parent.join(format!(".export-{id}"));
        let dest = parent.join(format!("royale-game-mini-{id}"));
        fs::create_dir(&work).map_err(|e| e.to_string())?;
        let result = self
            .write(&work)
            .and_then(|()| fs::rename(&work, &dest).map_err(|e| e.to_string()));
        if result.is_err() {
            let _ = fs::remove_dir_all(&work);
        }
        result.map(|()| dest.join("stage.psd"))
    }
    fn write(self, dir: &Path) -> Result<(), String> {
        let Self {
            w,
            h,
            mode,
            composite,
            layers,
            parts,
        } = self;
        let mut file =
            BufWriter::new(fs::File::create(dir.join("stage.psd")).map_err(|e| e.to_string())?);
        crate::psd::write(&mut file, w, h, &composite, &layers).map_err(|e| e.to_string())?;
        file.flush().map_err(|e| e.to_string())?;
        if matches!(mode, PsdMode::Adventure) {
            write_atlas(dir, w, h, &layers, parts)?;
        }
        Ok(())
    }
}
fn write_atlas(
    dir: &Path,
    w: u32,
    h: u32,
    layers: &[Layer],
    parts: Vec<(usize, String, String, String)>,
) -> Result<(), String> {
    // Shelf packing, with a transparent gutter between adjacent attachments.
    let limit = 2048.max(w.max(h) + 2);
    let mut pages = Vec::new();
    let mut entries = Vec::new();
    let (mut x, mut y, mut row, mut used) = (1, 1, 0, 1);
    let mut pending = Vec::new();
    for (i, actor, bone, slot) in parts {
        let layer = &layers[i];
        let Rect { width, height, .. } = layer.bounds;
        if x + width + 1 > limit {
            x = 1;
            y += row + 2;
            row = 0;
        }
        if y + height + 1 > limit {
            pages.push(save_page(dir, pages.len(), used, y.min(limit), &pending)?);
            pending.clear();
            (x, y, row, used) = (1, 1, 0, 1);
        }
        let atlas = Rect {
            x,
            y,
            width,
            height,
        };
        entries.push(Part {
            layer: layer.name.clone(),
            actor,
            bone,
            slot,
            stage: layer.bounds,
            page: pages.len(),
            atlas,
        });
        pending.push((atlas, layer));
        used = used.max(x + width + 1);
        x += width + 2;
        row = row.max(height);
    }
    if !pending.is_empty() {
        pages.push(save_page(dir, pages.len(), used, y + row + 1, &pending)?);
    }
    let manifest = serde_json::json!({ "version": 1, "width": w, "height": h, "pages": pages, "parts": entries });
    let json = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
    fs::write(dir.join("atlas.json"), json).map_err(|e| e.to_string())
}

fn save_page(
    dir: &Path,
    page: usize,
    w: u32,
    h: u32,
    parts: &[(Rect, &Layer)],
) -> Result<String, String> {
    let mut pixels = vec![0; (w * h * 4) as usize];
    for (r, layer) in parts {
        for (y, row) in layer.rgba.chunks_exact((r.width * 4) as usize).enumerate() {
            let start = ((r.y as usize + y) * w as usize + r.x as usize) * 4;
            pixels[start..start + row.len()].copy_from_slice(row);
        }
    }
    let filename = format!("atlas-{}.png", page + 1);
    image::save_buffer(dir.join(&filename), &pixels, w, h, image::ColorType::Rgba8)
        .map_err(|e| e.to_string())?;
    Ok(filename)
}

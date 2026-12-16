//! Capture.

use super::*;

impl Booth {
    pub fn capture_to(&mut self, path: &Path, width: u32, height: u32) -> Result<(), String> {
        let pixels = self.capture_pixels(width, height)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        image::save_buffer(path, &pixels, width, height, image::ColorType::Rgba8)
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn capture_pixels(&mut self, width: u32, height: u32) -> Result<Vec<u8>, String> {
        self.render(width, height, true)?;
        let mut image = self.target.texture.get_texture_data();
        let transparent = self.transparent && self.backgrounds[self.background].transparency_option;
        if transparent {
            unpremultiply(&mut image.bytes);
        }
        // macroquad Image::export_png flips GL readback, but panics on I/O errors.
        // Use the encoder directly so failures are reported in the UI.
        let stride = width as usize * 4;
        let mut pixels = vec![0; image.bytes.len()];
        for y in 0..height as usize {
            pixels[y * stride..(y + 1) * stride].copy_from_slice(
                &image.bytes[(height as usize - 1 - y) * stride..(height as usize - y) * stride],
            );
        }
        Ok(pixels)
    }
}

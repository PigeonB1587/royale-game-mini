//! Render.

use super::*;

impl Booth {
    pub(super) fn load_sprite(&mut self, path: &str) -> Result<(), String> {
        let path = crate::assets::logical_key(path);
        if self.sprites.contains_key(&path) {
            return Ok(());
        }
        let image = crate::assets::decode_png(crate::assets::path(&path))?;
        self.upload_sprite(path, &image)
    }
    pub(crate) fn upload_sprite(&mut self, path: String, image: &Image) -> Result<(), String> {
        let meta = sprite_metadata(&mut self.metadata, &path)?;
        if [image.width as u32, image.height as u32] != meta.size {
            return Err(format!("Sprite dimensions changed: {path}"));
        }
        let texture = Texture2D::from_image(image);
        texture.set_filter(if meta.filter_mode == 0 {
            FilterMode::Nearest
        } else {
            FilterMode::Linear
        });
        self.sprites.insert(path, (texture, meta));
        Ok(())
    }
    pub(super) fn sprite(
        &self,
        path: &str,
        position: [f32; 2],
        scale: [f32; 2],
        color: Color,
        size: Vec2,
    ) {
        if let Some((texture, meta)) = self.sprites.get(path) {
            let r = sprite_rect(meta, position, scale, size);
            draw_texture_ex(
                texture,
                r.x,
                r.y,
                color,
                DrawTextureParams {
                    dest_size: Some(vec2(r.w, r.h)),
                    flip_x: scale[0] < 0.0,
                    flip_y: scale[1] < 0.0,
                    ..Default::default()
                },
            );
        }
    }
    pub(crate) fn sprite_paths(&self, hide_background: bool) -> Vec<String> {
        let bg = &self.backgrounds[self.background];
        let mut paths = vec!["booth/shadow.png".into(), "booth/watermark.png".into()];
        if !hide_background {
            paths.push(resource_path(&bg.img));
            paths.extend(bg.layers.iter().map(|layer| resource_path(&layer.img)));
        }
        for c in &self.characters {
            if c.gem(1.0).is_some() {
                paths.push(format!("booth/gems/gem_{}.png", (c.level / 10).min(99)));
            }
        }
        paths
    }

    pub fn render(&mut self, width: u32, height: u32, capture: bool) -> Result<(), String> {
        self.render_with_marker(width, height, capture, None)
    }

    pub(crate) fn render_with_marker(
        &mut self,
        width: u32,
        height: u32,
        capture: bool,
        mut marker: Option<(Rect, &Texture2D)>,
    ) -> Result<(), String> {
        let (bg, hide_background, clear) = self.prepare_render(capture)?;
        let size = vec2(width as f32, height as f32);
        self.begin_render(size, clear);
        let view = Self::render_view(size);
        for item in self.draw_items(&bg, hide_background) {
            // The editor marker belongs on the ground, behind the scene entities.
            if !matches!(item, DrawItem::Background | DrawItem::Shadow(_))
                && let Some((rect, texture)) = marker.take()
            {
                draw_marker(rect, texture);
            }
            self.draw_item(item, &bg, size, view);
        }
        Self::end_render();
        Ok(())
    }

    pub(super) fn prepare_render(
        &mut self,
        capture: bool,
    ) -> Result<(Background, bool, Color), String> {
        let bg = self.backgrounds[self.background].clone();
        let transparent = capture && self.transparent && bg.transparency_option;
        let hide_background = transparent || (capture && bg.go_solid_on_record);
        for path in self.sprite_paths(hide_background) {
            self.load_sprite(&path)?;
        }
        let clear = if transparent {
            BLANK
        } else if hide_background {
            Color::new(bg.color[0], bg.color[1], bg.color[2], 1.0)
        } else {
            BLACK
        };
        Ok((bg, hide_background, clear))
    }

    pub(super) fn begin_render(&mut self, size: Vec2, clear: Color) {
        let (width, height) = (size.x as u32, size.y as u32);
        if self.target.texture.width() as u32 != width
            || self.target.texture.height() as u32 != height
        {
            self.target = render_target(width, height);
            self.target.texture.set_filter(FilterMode::Linear);
        }
        // With negative zoom, canvas Y is down inside the offscreen framebuffer.
        set_camera(&Camera2D {
            target: size * 0.5,
            zoom: vec2(2.0 / size.x, -2.0 / size.y),
            render_target: Some(self.target.clone()),
            ..Default::default()
        });
        clear_background(clear);
        gl_use_material(&self.sprite_material);
    }

    pub(super) fn draw_item(&mut self, item: DrawItem, bg: &Background, size: Vec2, view: Mat4) {
        match item {
            DrawItem::Background => {
                self.sprite(
                    &resource_path(&bg.img),
                    [0.0, 0.0],
                    [UNITY_SCALE; 2],
                    Color::new(bg.color[0], bg.color[1], bg.color[2], 1.0),
                    size,
                );
            }
            DrawItem::Shadow(i) => {
                let c = &self.characters[i];
                let p = &c.placement;
                let scale = perspective(bg, p.position[1]) * 0.9 * p.scale;
                let center = world_to_canvas(p.position, size);
                if let Some((texture, _)) = self.sprites.get("booth/shadow.png") {
                    let extent = vec2(2.59, 0.62) * scale * canvas_pixels_per_unit(size);
                    draw_texture_ex(
                        texture,
                        center.x - extent.x * 0.5,
                        center.y - extent.y * 0.5,
                        Color::new(1.0, 1.0, 1.0, p.shadow_alpha),
                        DrawTextureParams {
                            dest_size: Some(extent),
                            ..Default::default()
                        },
                    );
                }
            }
            DrawItem::Layer(i) => {
                let l = &bg.layers[i];
                self.sprite(
                    &resource_path(&l.img),
                    [l.offset_x * UNITY_SCALE, l.offset_y * UNITY_SCALE],
                    [UNITY_SCALE; 2],
                    WHITE,
                    size,
                );
            }
            DrawItem::Character(i) => {
                let c = &mut self.characters[i];
                let scale = perspective(bg, c.placement.position[1]);
                c.draw_world(view, scale, &self.target);
            }
            DrawItem::Gem(i) => {
                let c = &self.characters[i];
                let scale = perspective(bg, c.placement.position[1]);
                if let Some((pos, scale, alpha)) = c.gem(scale).filter(|_| self.render_options.gems)
                {
                    let path = format!("booth/gems/gem_{}.png", (c.level / 10).min(99));
                    self.sprite(&path, pos, scale, Color::new(1.0, 1.0, 1.0, alpha), size);
                }
            }
            DrawItem::Pet(i) => {
                let c = &mut self.characters[i];
                let pos = c.pet_position(perspective(bg, c.placement.position[1]));
                c.draw_pet(view, pos, perspective(bg, pos[1]), &self.target);
            }
            DrawItem::Watermark => {
                let s = size.y / 1080.0;
                if let Some((texture, _)) = self.sprites.get("booth/watermark.png") {
                    let x = if self.watermark == Watermark::Right {
                        size.x - 250.0 * s
                    } else {
                        30.0 * s
                    };
                    draw_texture_ex(
                        texture,
                        x,
                        size.y - 153.0 * s,
                        WHITE,
                        DrawTextureParams {
                            dest_size: Some(vec2(220.0, 128.0) * s),
                            ..Default::default()
                        },
                    );
                }
            }
        }
    }

    pub(super) fn draw_items(&self, bg: &Background, hide_background: bool) -> Vec<DrawItem> {
        let mut items = Vec::new();
        if !hide_background {
            items.push(DrawItem::Background);
        }
        let count = self.active_count();
        if self.render_options.shadows {
            items.extend((0..count).map(DrawItem::Shadow));
        }
        let mut sorted = Vec::new();
        if !hide_background {
            for (i, l) in bg.layers.iter().enumerate() {
                sorted.push(((l.offset_y + l.z_offset) * UNITY_SCALE, DrawItem::Layer(i)));
            }
        }
        for (i, c) in self.characters.iter().take(count).enumerate() {
            sorted.push((c.placement.position[1], DrawItem::Character(i)));
            if self.render_options.pets && c.has_pet() {
                sorted.push((
                    c.pet_position(perspective(bg, c.placement.position[1]))[1],
                    DrawItem::Pet(i),
                ));
            }
        }
        // Stable ordering matches Unity at equal depth; smaller Z draws last.
        sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, item) in sorted.into_iter().rev() {
            items.push(item);
            if let DrawItem::Character(i) = item {
                let c = &self.characters[i];
                if self.render_options.gems
                    && c.gem(perspective(bg, c.placement.position[1])).is_some()
                {
                    items.push(DrawItem::Gem(i));
                }
            }
        }
        if self.watermark != Watermark::Hidden {
            items.push(DrawItem::Watermark);
        }
        items
    }

    pub(super) fn render_view(size: Vec2) -> Mat4 {
        let half = camera_half_height(size);
        Mat4::orthographic_rh_gl(
            -half * size.x / size.y,
            half * size.x / size.y,
            -half,
            half,
            -1.0,
            1.0,
        )
    }

    pub(super) fn end_render() {
        unsafe {
            get_internal_gl().flush();
        }
        gl_use_default_material();
        set_default_camera();
    }
}

fn draw_marker(rect: Rect, texture: &Texture2D) {
    let size = vec2(texture.width(), texture.height());
    let size = size * (rect.w / size.x).min(rect.h / size.y);
    let origin = rect.center() - size * 0.5;
    draw_texture_ex(
        texture,
        origin.x,
        origin.y,
        WHITE,
        DrawTextureParams {
            dest_size: Some(size),
            ..Default::default()
        },
    );
}

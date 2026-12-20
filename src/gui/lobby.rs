//! Artwork layers from the Unity lobby, independent of its menu behavior.
use super::layout;
use macroquad::prelude::*;

macro_rules! art {
    ($name:literal) => {
        include_bytes!(concat!("../../assets/ui/lobby/", $name, ".png"))
    };
}

pub(super) fn texture(bytes: &[u8]) -> Texture2D {
    let texture = Texture2D::from_file_with_format(bytes, Some(ImageFormat::Png));
    texture.set_filter(FilterMode::Linear);
    texture
}

pub struct Lobby {
    sky: Texture2D,
    landscape: Texture2D,
    airport: Texture2D,
    shore: Texture2D,
    cliff: Texture2D,
    clouds: Texture2D,
    near_cloud: Texture2D,
    fox: Texture2D,
}

impl Lobby {
    pub fn new() -> Self {
        Self {
            sky: texture(art!("NewMenuSceneSeaSky")),
            landscape: texture(art!("NewMenuSceneMain")),
            airport: texture(art!("NewMenuSceneNewAirport")),
            shore: texture(art!("NewMenuSceneForeground")),
            cliff: texture(art!("NewMenuSceneFrontCliff")),
            clouds: texture(art!("NewMenuSceneCloudSheet")),
            near_cloud: texture(art!("NewMenuSceneFrontCloud")),
            fox: texture(art!("loading_fox_sheet")),
        }
    }

    pub fn draw(&self) {
        layout::screen_camera();
        clear_background(Color::from_rgba(198, 227, 255, 255));
        let screen = vec2(screen_width(), screen_height());
        let scale = (screen.x / 1920.0).max(screen.y / 1080.0);
        let origin = (screen - vec2(1920.0, 1080.0) * scale) * 0.5;
        let t = get_time() as f32;
        let layer = |texture: &Texture2D, pos: Vec2, size: Vec2, alpha: f32| {
            let p = origin + pos * scale;
            draw_texture_ex(
                texture,
                p.x,
                p.y,
                Color::new(1.0, 1.0, 1.0, alpha),
                DrawTextureParams {
                    dest_size: Some(size * scale),
                    ..Default::default()
                },
            );
        };
        // Unity uses eight source pixels per world unit for these layers.
        layer(&self.sky, vec2(0.0, -4.0), vec2(1920.0, 440.0), 1.0);
        let scenery = |texture: &Texture2D, x, y| {
            layer(
                texture,
                vec2(x, y),
                vec2(texture.width(), texture.height()),
                1.0,
            );
        };
        scenery(&self.landscape, 0.0, 152.8);
        // Transparent gutters separate each of the five irregular cloud sprites.
        for (i, (y, speed, width, src)) in [
            (82., 18., 208., Rect::new(2., 16., 117., 36.)),
            (125., 26., 388., Rect::new(3., 74., 318., 66.)),
            (215., 15., 150., Rect::new(4., 152., 102., 54.)),
            (48., 12., 186., Rect::new(5., 215., 198., 72.)),
            (187., 21., 132., Rect::new(4., 298., 108., 49.)),
        ]
        .into_iter()
        .enumerate()
        {
            let x = (t * speed + i as f32 * 790.0).rem_euclid(1920.0 + width) - width;
            let pos = origin + vec2(x, y) * scale;
            draw_texture_ex(
                &self.clouds,
                pos.x,
                pos.y,
                Color { a: 0.72, ..WHITE },
                DrawTextureParams {
                    source: Some(src),
                    dest_size: Some(vec2(width, width * src.h / src.w) * scale),
                    ..Default::default()
                },
            );
        }
        scenery(&self.cliff, 1312.8, 414.0);
        layer(
            &self.near_cloud,
            vec2(1920.0 - (t * 37.0 + 470.0).rem_euclid(2500.0), 456.0),
            vec2(580.0, 420.0),
            0.56,
        );
        scenery(&self.shore, 0.0, 604.0);
        scenery(&self.airport, 0.0, 0.0);
    }

    pub fn draw_fox(&self, center: Vec2, size: f32) {
        let frame = (get_time() * 30.0) as u32 % 60;
        let p = center - Vec2::splat(size * 0.5);
        draw_texture_ex(
            &self.fox,
            p.x,
            p.y,
            WHITE,
            DrawTextureParams {
                source: Some(Rect::new(
                    (frame % 8) as f32 * 128.0,
                    (frame / 8) as f32 * 128.0,
                    128.0,
                    128.0,
                )),
                dest_size: Some(Vec2::splat(size)),
                ..Default::default()
            },
        );
    }
}

use super::*;

#[test]
fn booth_camera_and_pointer_projection_agree_across_aspects() {
    let pos = [2., -1.5];
    for (size, pixels_per_unit) in [
        (vec2(1280., 720.), 72.),
        (vec2(1600., 720.), 90.),
        (vec2(600., 900.), 90.),
    ] {
        let point = world_to_canvas(pos, size);
        assert!((point - size * 0.5 - vec2(pos[0], -pos[1]) * pixels_per_unit).length() < 0.001);
        let ndc = Booth::render_view(size).transform_point3(Vec3::new(pos[0], pos[1], 0.));
        assert!((point - vec2(ndc.x + 1., 1. - ndc.y) * size * 0.5).length() < 0.001);
        assert!((Vec2::from(canvas_to_world(point, size)) - Vec2::from(pos)).length() < 0.001);
    }
}

#[test]
fn resource_keys_normalize_explicit_windows_and_mixed_separators() {
    for input in [
        "Booth/SaW/Background",
        r"Booth\SaW\Background",
        r"Booth/SaW\Background",
    ] {
        assert_eq!(resource_path(input), "booth/saw/background.png");
    }
    assert_eq!(
        crate::assets::logical_key(r"booth\gems/gem_0.png"),
        "booth/gems/gem_0.png"
    );
}

#[test]
fn sprite_metadata_cache_uses_portable_keys_for_common_sprites_and_all_gems() {
    let mut cache = HashMap::new();
    let paths = ["booth/shadow.png", "booth/watermark.png"]
        .into_iter()
        .map(str::to_owned)
        .chain((0..100).map(|level| format!("booth/gems/gem_{level}.png")));
    for path in paths {
        // Deliberately synthesize Windows input on Linux, without Path::join.
        let windows = path.replace('/', "\\");
        let meta = sprite_metadata(&mut cache, &windows).unwrap();
        assert!(
            cache.contains_key(&path),
            "Non-portable metadata key: {path}"
        );
        assert!(!cache.contains_key(&windows));
        let cached_count = cache.len();
        let again = sprite_metadata(&mut cache, &path).unwrap();
        assert_eq!(cache.len(), cached_count);
        assert_eq!(again.size, meta.size);
        assert_eq!(
            image::image_dimensions(crate::assets::path(&path)).unwrap(),
            (meta.size[0], meta.size[1])
        );
    }
    // Loading shadow also caches the three common background sprites.
    assert_eq!(cache.len(), 105);
    assert!(cache.keys().all(|key| !key.contains('\\')));
    // Missing entries must still fail instead of silently hiding bad data.
    assert!(
        sprite_metadata(&mut cache, r"booth\missing.png")
            .unwrap_err()
            .contains("Missing metadata for booth/missing.png")
    );
}

#[test]
fn unity_sprites_have_valid_metadata_and_all_references_resolve() {
    let backgrounds: Vec<Background> = serde_json::from_str(crate::assets::BOOTH_CONFIG).unwrap();
    assert_eq!(backgrounds.len(), 15);
    let mut cache = HashMap::new();
    for bg in backgrounds {
        for reference in std::iter::once(&bg.img)
            .chain(std::iter::once(&bg.thumb))
            .chain(bg.layers.iter().map(|l| &l.img))
        {
            let path = resource_path(reference);
            let windows = path.replace('/', "\\");
            let meta = sprite_metadata(&mut cache, &windows).unwrap();
            assert!(cache.contains_key(&path));
            assert!(meta.pixels_per_unit > 0.0);
            assert!(meta.size.iter().all(|v| *v > 0));
            assert_eq!(
                image::image_dimensions(crate::assets::path(&path)).unwrap(),
                (meta.size[0], meta.size[1])
            );
        }
        assert!((perspective(&bg, -5.0) - 1.0).abs() < 0.1);
        assert!(perspective(&bg, 5.0) >= 0.15);
    }
}
#[test]
fn pivot_coordinate_depth_and_alpha_conversion() {
    let meta = SpriteMeta {
        size: [80, 40],
        pixels_per_unit: 8.0,
        pivot: [0.0, 0.0],
        filter_mode: 1,
    };
    let size = vec2(1280.0, 720.0);
    let pos = [-2.0, 1.0];
    let r = sprite_rect(&meta, pos, [UNITY_SCALE; 2], size);
    let anchor = world_to_canvas(pos, size);
    assert!((r.x - anchor.x).abs() < 0.001);
    assert!((r.y + r.h - anchor.y).abs() < 0.001);
    let restored = canvas_to_world(anchor, size);
    for i in 0..2 {
        assert!((restored[i] - pos[i]).abs() < 0.001)
    }
    let mut bytes = [64, 32, 16, 128, 5, 6, 7, 0];
    unpremultiply(&mut bytes);
    assert_eq!(bytes, [128, 64, 32, 128, 0, 0, 0, 0]);
}

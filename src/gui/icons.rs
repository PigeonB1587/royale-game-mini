//! Unity inventory fallback and optional white silhouettes, retaining source alpha.

pub const FALLBACK: &str = crate::assets::FALLBACK_ICON;

pub fn path(icon: &str) -> String {
    if icon.starts_with("DLC/") {
        return icon.to_owned();
    }
    let path = format!("{}/icons/{}.png", crate::assets::ROOT, icon.to_lowercase());
    if icon.is_empty() || !std::path::Path::new(&path).is_file() {
        FALLBACK.into()
    } else {
        path
    }
}

pub(super) fn whiten(bytes: &mut [u8]) {
    for pixel in bytes.as_chunks_mut::<4>().0 {
        pixel[..3].fill(255);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_empty_and_fake_paths_use_unity_rejection_letter() {
        for icon in ["", "fake/path", "UI/InventoryIcons/not_a_real_icon"] {
            assert_eq!(path(icon), FALLBACK);
        }
        assert_eq!(
            path("UI/InventoryIcons/emote-dance1"),
            "assets/icons/ui/inventoryicons/emote-dance1.png"
        );
        assert!(std::path::Path::new(FALLBACK).is_file());
    }

    #[test]
    fn white_icons_preserve_every_alpha_value() {
        let mut image = image::open(crate::assets::path(
            "icons/ui/inventoryicons/gun_ak_grey.png",
        ))
        .unwrap()
        .into_rgba8();
        let alpha: Vec<_> = image.pixels().map(|pixel| pixel[3]).collect();
        whiten(image.as_mut());
        for (pixel, alpha) in image.pixels().zip(alpha) {
            assert_eq!(pixel.0, [255, 255, 255, alpha]);
        }
    }
}

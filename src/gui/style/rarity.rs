//! Preview animal and cosmetic rarity from the PlayFab catalog, keyed by inventory ID.
use crate::i18n::{Key, tr};
use macroquad::prelude::{Color, WHITE};
use serde::Deserialize;
use std::{collections::HashMap, sync::OnceLock};

const STANDARD: &str = "icons/ui/Non_Premium_Icons_All_round.png";
static ITEMS: OnceLock<HashMap<String, (Rarity, String)>> = OnceLock::new();
pub(super) fn warm() {
    ITEMS.get_or_init(|| match crate::assets::read_config("catalog") {
        Ok(response) => index(response),
        Err(error) => {
            tracing::warn!("Cannot load Preview cosmetic rarity: {error}");
            HashMap::new()
        }
    });
}
const DARK_GRAY: Color = Color::from_rgba(0x1A, 0x1F, 0x1B, 255);
const MYTHIC: Color = Color::from_rgba(0xF5, 0x80, 0x3D, 255);
const COLORS: [Color; 4] = [
    Color::from_rgba(0x6C, 0xBE, 0x00, 255), // Uncommon
    Color::from_rgba(0x01, 0xB5, 0xF2, 255), // Rare
    Color::from_rgba(0x87, 0x33, 0xC7, 255), // Epic
    Color::from_rgba(0xF7, 0xCE, 0x0F, 255), // Legendary
];
const PREMIUM: [&str; 4] = [
    "icons/ui/Premium_Icons_Uncommon_round.png",
    "icons/ui/Premium_Icons_Rare_round.png",
    "icons/ui/Premium_Icons_Epic_round.png",
    "icons/ui/Premium_Icons_Legendary_round.png",
];

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Rarity {
    tier: Option<u8>,
    premium: bool,
}

pub(super) fn description(id: &str) -> &'static str {
    ITEMS
        .get()
        .and_then(|items| items.get(id))
        .map_or("", |v| v.1.as_str())
}
impl Rarity {
    pub(super) fn badge(self) -> (&'static str, Color) {
        match self.tier {
            Some(1) => (tr(Key::Uncommon), self.color()),
            Some(2) => (tr(Key::Rare), self.color()),
            Some(3) => (tr(Key::Epic), Color::from_rgba(189, 105, 255, 255)),
            Some(4) => (tr(Key::Legendary), self.color()),
            Some(5) => (tr(Key::Mythic), self.color()),
            _ => (tr(Key::Common), Color::from_rgba(185, 195, 210, 255)),
        }
    }
    pub(super) fn color(self) -> Color {
        match self.tier {
            Some(5) => MYTHIC,
            Some(0) | None => Color::from_rgba(98, 109, 120, 255),
            _ => {
                Self {
                    premium: false,
                    ..self
                }
                .background()
                .1
            }
        }
    }
    pub(super) fn premium_pattern(self) -> Option<&'static str> {
        match self.tier {
            Some(tier @ 1..=4) if self.premium => Some(PREMIUM[usize::from(tier - 1)]),
            _ => None,
        }
    }
    pub(super) fn background(self) -> (&'static str, Color) {
        if self.tier == Some(5) {
            return (STANDARD, MYTHIC);
        }
        let Some(tier @ 1..=4) = self.tier else {
            return (STANDARD, DARK_GRAY);
        };
        if let Some(pattern) = self.premium_pattern() {
            (pattern, WHITE)
        } else {
            (STANDARD, COLORS[usize::from(tier - 1)])
        }
    }
}

#[derive(Deserialize)]
pub(super) struct Response {
    data: Catalog,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Catalog {
    catalog: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Entry {
    item_id: String,
    description: Option<String>,
    custom_data: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct CustomData {
    rarity: Option<String>,
}

fn index(response: Response) -> HashMap<String, (Rarity, String)> {
    response
        .data
        .catalog
        .into_iter()
        .map(|entry| {
            let tier = entry
                .custom_data
                .as_deref()
                .and_then(|value| serde_json::from_str::<CustomData>(value).ok())
                .and_then(|data| data.rarity?.parse::<u8>().ok())
                .filter(|&tier| tier <= 5);
            let premium = entry.tags.iter().any(|tag| tag == "vip");
            (
                entry.item_id,
                (
                    Rarity { tier, premium },
                    entry.description.unwrap_or_default(),
                ),
            )
        })
        .collect()
}

pub(super) fn for_item(w: &crate::wardrobe::Wardrobe, id: &str) -> Rarity {
    if let Some(entry) = w.library.metadata.catalog.get(id) {
        return Rarity {
            tier: Some(entry.rarity),
            premium: entry.premium,
        };
    }
    lookup(id)
}

pub(super) fn lookup(id: &str) -> Rarity {
    ITEMS
        .get()
        .and_then(|items| items.get(id))
        .map(|v| v.0)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_nested_rarity_and_the_exact_vip_tag() {
        let entries = index(
            serde_json::from_str(
                r#"{"data":{"Catalog":[
            {"ItemId":"rare","Description":"限定 | TeTo","CustomData":"{\"Rarity\":\"2\"}","Tags":["vip"]},
            {"ItemId":"non-premium","CustomData":"{\"Rarity\":\"2\"}","Tags":["not-vip"]},
            {"ItemId":"invalid","CustomData":"not json"},
            {"ItemId":"unknown","CustomData":"{\"Rarity\":\"9\"}"}
        ]}}"#,
            )
            .unwrap(),
        );
        assert!(entries["rare"].0 > entries["non-premium"].0);
        assert_eq!(entries["rare"].1, "限定 | TeTo");
        assert!(entries["non-premium"].1.is_empty());
        assert_eq!(
            entries["rare"].0.background(),
            ("icons/ui/Premium_Icons_Rare_round.png", WHITE)
        );
        assert_eq!(entries["non-premium"].0.background().0, STANDARD);
        assert!(entries["invalid"].0 == Rarity::default());
        assert!(entries["unknown"].0 == Rarity::default());
    }

    #[test]
    fn backgrounds_use_fixed_colors_and_original_premium_textures() {
        for (tier, (name, [r, g, b])) in [
            ("Uncommon", [108, 190, 0]),
            ("Rare", [1, 181, 242]),
            ("Epic", [135, 51, 199]),
            ("Legendary", [247, 206, 15]),
        ]
        .into_iter()
        .enumerate()
        {
            let tier = Some(tier as u8 + 1);
            let (path, tint) = Rarity {
                tier,
                premium: true,
            }
            .background();
            assert_eq!(path, format!("icons/ui/Premium_Icons_{name}_round.png"));
            assert_eq!(tint, WHITE);
            assert!(crate::assets::decode_png(crate::assets::path(path)).is_ok());
            assert_eq!(
                Rarity {
                    tier,
                    premium: false
                }
                .background(),
                (STANDARD, Color::from_rgba(r, g, b, 255))
            );
        }
        assert!(crate::assets::decode_png(crate::assets::path(STANDARD)).is_ok());
        for tier in [None, Some(0)] {
            for premium in [false, true] {
                assert_eq!(Rarity { tier, premium }.background(), (STANDARD, DARK_GRAY));
            }
        }
    }

    #[test]
    fn mythic_theme_matches_badge_and_background() {
        for premium in [false, true] {
            let rarity = Rarity {
                tier: Some(5),
                premium,
            };
            let orange = Color::from_rgba(245, 128, 61, 255);
            assert_eq!(
                rarity.badge(),
                (crate::i18n::tr(crate::i18n::Key::Mythic), orange)
            );
            assert_eq!(rarity.background(), (STANDARD, orange));
        }
    }
}

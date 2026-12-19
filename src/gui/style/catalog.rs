//! Localized inventory search and category indexing.
use super::rarity::{self, Rarity};

use unicode_normalization::UnicodeNormalization;

fn normalize(text: &str, japanese: bool) -> String {
    text.nfkc()
        .map(|c| {
            if japanese && ('\u{30a1}'..='\u{30f6}').contains(&c) {
                char::from_u32(c as u32 - 0x60).unwrap()
            } else {
                c
            }
        })
        .collect::<String>()
        .to_lowercase()
}

fn matches_query(name: &str, id: &str, query: &str) -> bool {
    query
        .split_whitespace()
        .all(|word| name.contains(word) || id.contains(word))
}

// Normalize once per query and once per candidate, never once per word.
fn localized_match(name: &str, id: &str, query: &str, japanese: bool) -> bool {
    query.is_empty() || matches_query(&normalize(name, japanese), &normalize(id, japanese), query)
}

pub(super) fn entry(
    wardrobe: &crate::wardrobe::Wardrobe,
    tab: usize,
    index: usize,
) -> (&str, &str) {
    if tab == 0 {
        let c = &wardrobe.characters[index];
        (&c.icon, &c.inventory_id)
    } else if tab < 6 {
        let c = &wardrobe.items[tab - 1][index];
        (&c.icon, &c.inventory_id)
    } else {
        let c = &wardrobe.equipment_catalog.categories[tab - 6].entries[index];
        (&c.icon, &c.id)
    }
}

pub(super) fn filter(
    wardrobe: &crate::wardrobe::Wardrobe,
    tab: usize,
    search: &str,
) -> (Vec<usize>, usize, usize) {
    let total = if tab == 0 {
        wardrobe.characters.len()
    } else if tab < 6 {
        wardrobe.items[tab - 1].len()
    } else {
        wardrobe.equipment_catalog.categories[tab - 6].entries.len()
    };
    let japanese = wardrobe.language == "japanese";
    let query = normalize(search, japanese);
    let mut filtered: Vec<usize> = (0..total)
        .filter(|&index| {
            let (_, id) = entry(wardrobe, tab, index);
            let name = if is_empty_cosmetic(tab, index) {
                wardrobe.search_name("None")
            } else {
                wardrobe.search_name(id)
            };
            localized_match(name, id, &query, japanese)
        })
        .collect();
    {
        sort_by_rarity(&mut filtered, tab, |index| {
            rarity::for_item(wardrobe, entry(wardrobe, tab, index).1)
        });
    }
    let selected = if tab == 0 {
        wardrobe.current_character
    } else if tab < 6 {
        wardrobe.selected[tab - 1]
    } else {
        wardrobe
            .equipment_catalog
            .selected(&wardrobe.equipment, tab - 6)
    };
    (filtered, total, selected)
}

pub(super) fn is_empty_cosmetic(tab: usize, index: usize) -> bool {
    (1..6).contains(&tab) && index == 0
}

fn sort_by_rarity(indices: &mut [usize], tab: usize, rarity: impl Fn(usize) -> Rarity) {
    indices.sort_by_cached_key(|&index| (!is_empty_cosmetic(tab, index), rarity(index)));
}

#[cfg(test)]
mod tests {
    use super::{localized_match, normalize, rarity, sort_by_rarity};
    fn matches_query(name: &str, id: &str, query: &str) -> bool {
        localized_match(name, id, &normalize(query, false), false)
    }
    use std::collections::HashMap;
    #[test]
    fn cosmetic_order_keeps_none_first_and_uses_premium_as_a_tiebreaker() {
        rarity::warm();
        let ids = [
            "None",
            "ClothesSuitBlack",    // Epic, non-premium
            "HatCrown",            // Epic, premium
            "HatHelmetSAW",        // Rare, premium
            "ClothesPrincessPink", // Legendary, non-premium
            "GlassesHearts",       // Epic, premium
            "missing-from-catalog",
            "HatBeanieBlue", // Special, non-premium
        ];
        let mut indices = [1, 2, 3, 4, 5, 6, 7, 0];
        sort_by_rarity(&mut indices, 1, |index| rarity::lookup(ids[index]));
        assert_eq!(indices, [0, 6, 3, 1, 2, 5, 4, 7]);
    }

    #[test]
    fn animals_rank_base_and_skin_ids_without_pinning_the_first_animal() {
        rarity::warm();
        let ids = [
            "CharFox",
            "CharFox_SkinYellow",
            "CharFox_SkinFire",
            "CharFox_SkinRotting",
        ];
        let mut indices = [0, 1, 2, 3];
        sort_by_rarity(&mut indices, 0, |index| rarity::lookup(ids[index]));
        assert_eq!(indices, [0, 1, 2, 3]);
    }

    #[test]
    fn japanese_search_matches_unity_kana_and_width_rules() {
        assert_eq!(normalize("ＦＯＸ ｷﾂﾈ", true), normalize("fox きつね", true));
        assert!(matches_query(
            &normalize("スーパーキツネ", true),
            "CharFox",
            &normalize("ｷﾂﾈ", true)
        ));
        assert!(matches_query("超级狐狸", "CharFox", "狐狸"));
    }
    #[test]
    fn search_matches_names_ids_and_multiple_words() {
        assert!(matches_query(
            "Super Yellow Fox",
            "CharFox_Yellow",
            "yellow fox"
        ));
        assert!(matches_query(
            "Super Yellow Fox",
            "CharFox_Yellow",
            "charfox"
        ));
        assert!(matches_query("None", "Neck_Null", "none"));
        assert!(matches_query("Super Fox", "CharFox", "  "));
        assert!(!matches_query("Super Fox", "CharFox", "blue"));
    }
    #[test]
    fn localized_search_uses_translation_and_keeps_id_lookup() {
        let languages: HashMap<String, HashMap<String, String>> =
            serde_json::from_str(crate::assets::LANGUAGES).unwrap();
        for (language, _) in crate::i18n::LANGUAGES {
            let japanese = language == "japanese";
            let name = &languages["Item.CharFox"][language];
            assert!(!name.is_empty());
            assert!(
                localized_match(name, "CharFox", &normalize(name, japanese), japanese),
                "{language}"
            );
            assert!(localized_match(name, "CharFox", "charfox", japanese));
            if language != "schinese" {
                assert!(!localized_match(name, "CharFox", "超级狐狸", japanese));
            }
        }
        let chinese = &languages["Item.CharFox"]["schinese"];
        assert!(matches_query(chinese, "charfox", "狐狸"));
        assert!(!matches_query(chinese, "charfox", "super"));
        assert!(matches_query(chinese, "charfox", "charfox"));
    }
}

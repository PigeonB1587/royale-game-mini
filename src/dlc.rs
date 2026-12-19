//! Only the six cosmetic lists are extensible. IDs belong to the main package
//! first, then to installed packages. Directory order breaks ties for manually copied packs.
use crate::wardrobe::Item;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

pub(crate) const ROOT: &str = "DLC";
pub(crate) const CATEGORIES: [&str; 6] =
    ["neck", "clothes", "glasses", "hats", "beards", "umbrellas"];
// raw-unity-project/ExportedProject/ProjectSettings/{ProjectSettings.asset,ProjectVersion.txt}.
pub(crate) const MAIN_VERSION: &str = "v2.4  ·  Unity 2021.3.45f2";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Manifest {
    pub format: u32,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub names: HashMap<String, String>,
    pub version: String,
    pub spine: String,
    pub categories: Vec<String>,
}

pub(crate) fn valid_id(id: &str) -> bool {
    (1..=48).contains(&id.len())
        && id != "main"
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
}

impl Manifest {
    pub(crate) fn display_name(&self, language: &str) -> &str {
        self.names
            .get(language)
            .or_else(|| self.names.get("english"))
            .map_or(&self.name, String::as_str)
    }

    pub fn valid(&self) -> bool {
        let text = |v: &str| !v.trim().is_empty() && v.len() <= 96 && !v.contains(char::is_control);
        self.format == 1
            && self.spine == "4.2"
            && valid_id(&self.id)
            && text(&self.name)
            && self.names.iter().all(|(locale, name)| {
                crate::i18n::LANGUAGES.iter().any(|(id, _)| id == locale) && text(name)
            })
            && text(&self.version)
            && !self.categories.is_empty()
            && self
                .categories
                .iter()
                .all(|v| CATEGORIES.contains(&v.as_str()))
            && self.categories.iter().collect::<HashSet<_>>().len() == self.categories.len()
    }
}

pub(crate) type Text = HashMap<String, String>;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Entry {
    pub rarity: u8,
    pub description: String,
    #[serde(default)]
    pub premium: bool,
}

#[derive(Default)]
pub(crate) struct Metadata {
    pub names: HashMap<String, Text>,
    pub descriptions: HashMap<String, Text>,
    pub catalog: HashMap<String, Entry>,
}

pub(crate) struct Package {
    pub manifest: Manifest,
    pub lists: [Vec<Item>; 6],
    pub metadata: Metadata,
    pub shapes: crate::wardrobe::Shapes,
    pub atlas: String,
}

pub(crate) struct Installed {
    pub manifest: Manifest,
    pub ids: HashSet<String>,
}

#[derive(Default)]
pub(crate) struct Library {
    pub installed: Vec<Installed>,
    pub errors: Vec<String>,
    pub metadata: Metadata,
    pub shapes: crate::wardrobe::Shapes,
}

pub(crate) struct Cosmetics {
    pub lists: [Vec<Item>; 6],
    pub library: Library,
    pub atlases: Vec<String>,
}

impl Cosmetics {
    pub fn append(&mut self, mut package: Package, seen: &mut HashSet<String>) {
        let mut ids = HashSet::new();
        for (target, list) in self.lists.iter_mut().zip(package.lists) {
            for mut item in list {
                if !seen.insert(item.inventory_id.clone()) {
                    continue;
                }
                ids.insert(item.inventory_id.clone());
                let id = &item.inventory_id;
                let meta = &mut self.library.metadata;
                if let Some(names) = package.metadata.names.remove(id) {
                    meta.names.insert(id.clone(), names);
                }
                if let Some(entry) = package.metadata.catalog.remove(id) {
                    if let Some(text) = package.metadata.descriptions.get(&entry.description) {
                        meta.descriptions.insert(id.clone(), text.clone());
                    }
                    meta.catalog.insert(id.clone(), entry);
                }
                item.icon = format!("{ROOT}/{}/icons/{}.png", package.manifest.id, item.icon);
                target.push(item);
            }
        }
        self.library.shapes.extend(package.shapes);
        self.library.installed.push(Installed {
            manifest: package.manifest,
            ids,
        });
        self.atlases.push(package.atlas);
    }
}

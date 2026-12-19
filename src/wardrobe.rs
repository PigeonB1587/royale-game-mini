//! Config-driven appearance, matching SARCharacterController's custom-skin rules.
use crate::{
    equipment,
    model::{Action, EquipmentData},
};
use rusty_spine::{Atlas, Physics, SkeletonData, Skin, c::*, controller::SkeletonController};
use serde::Deserialize;
use std::{collections::HashMap, ffi::CString, sync::Arc};
mod catalog;
mod shapes;
pub(crate) use catalog::Catalog;
pub(crate) use shapes::Shapes;

pub const CATEGORIES: [&str; 5] = ["Neck", "Clothes", "Glasses", "Hat", "Beard"];
type Translations = HashMap<String, HashMap<String, String>>;

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterItem {
    pub parent_char: Option<String>,
    pub head_icon: Option<String>,
    pub icon: String,
    #[serde(rename = "inventoryID")]
    pub inventory_id: String,
    pub spine_skin: String,
    pub spine_base_skin: String,
    #[serde(default)]
    pub needs_cut_hats: bool,
    #[serde(default)]
    pub custom_shia_headband: bool,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub icon: String,
    #[serde(rename = "inventoryID")]
    pub inventory_id: String,
    #[serde(default)]
    pub use_cosmetics_anim_track: bool,
    #[serde(default)]
    pub spine_parts: Vec<Part>,
    #[serde(default)]
    pub hide_hair1: bool,
    #[serde(default)]
    pub hide_hair2: bool,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub skin: String,
    pub slot: String,
    pub template: String,
    pub region: String,
    pub region_cut: Option<String>,
    pub include_front: Option<bool>,
}

pub struct Wardrobe {
    pub characters: Arc<Vec<CharacterItem>>,
    pub items: Arc<[Vec<Item>; 5]>,
    pub selected: [usize; 5],
    pub category: usize,
    pub current_character: usize,
    // Keep original attachments and their atlas alive until the custom skin is dropped.
    custom_skin: Option<Skin>,
    data: Arc<SkeletonData>,
    atlas: Arc<Atlas>,
    visible: Vec<(String, String, u8)>,
    hidden: Vec<String>,
    names: Arc<Translations>,
    descriptions: Arc<Translations>,
    pub language: String,
    pub available_languages: Arc<Vec<String>>,
    pub equipment_catalog: Arc<equipment::Catalog>,
    pub equipment: EquipmentData,
    pub action: Action,
    umbrella_atlas: Arc<Atlas>,
    pub(crate) library: Arc<crate::dlc::Library>,
    dlc_atlases: Arc<Vec<Atlas>>,
}

fn read<T: serde::de::DeserializeOwned>(name: &str) -> Result<T, String> {
    crate::assets::read_config(name)
}

fn localized_description<'a>(
    descriptions: &'a Translations,
    language: &str,
    text: &'a str,
) -> &'a str {
    let key = text.trim();
    if key.is_empty() {
        return "";
    }
    descriptions
        .get(key)
        .and_then(|translations| {
            [language, "english"].into_iter().find_map(|language| {
                translations
                    .get(language)
                    .map(String::as_str)
                    .filter(|text| !text.trim().is_empty())
            })
        })
        .unwrap_or(key)
}

impl Wardrobe {
    pub fn display_description<'a>(&'a self, id: &str, text: &'a str) -> &'a str {
        let meta = &self.library.metadata;
        if let Some(entry) = meta.catalog.get(id) {
            return meta
                .descriptions
                .get(id)
                .and_then(|v| v.get(&self.language).or_else(|| v.get("english")))
                .unwrap_or(&entry.description);
        }
        localized_description(&self.descriptions, &self.language, text)
    }
    pub fn display_name<'a>(&'a self, id: &'a str) -> &'a str {
        self.library
            .metadata
            .names
            .get(id)
            .or_else(|| self.names.get(id))
            .and_then(|v| {
                v.get(&self.language)
                    .filter(|s| !s.is_empty())
                    .or_else(|| v.get("english"))
                    .or_else(|| v.get("schinese"))
            })
            .map(String::as_str)
            .unwrap_or(id)
    }
    pub fn category_name<'a>(&'a self, id: &'a str) -> &'a str {
        let base = id.split_once('_').map_or(id, |(base, _)| base);
        if self.names.contains_key(base) {
            self.display_name(base)
        } else {
            self.display_name(id)
        }
    }
    pub fn none_name(&self) -> &str {
        self.display_name("None")
    }
    /// Search only the selected translation; display fallback must not affect filtering.
    pub fn search_name<'a>(&'a self, id: &str) -> &'a str {
        self.library
            .metadata
            .names
            .get(id)
            .or_else(|| self.names.get(id))
            .and_then(|names| names.get(&self.language))
            .map(String::as_str)
            .unwrap_or("")
    }
    pub fn load(data: Arc<SkeletonData>, atlas: Arc<Atlas>, skin: &str) -> Result<Self, String> {
        let configured: Vec<CharacterItem> = read("characters")?;
        let characters: Vec<_> = configured
            .into_iter()
            .filter(|item| {
                let valid = data.find_skin(&item.spine_skin).is_some()
                    && data.find_skin(&item.spine_base_skin).is_some();
                if !valid {
                    tracing::warn!(
                        "Skipping unavailable character {} ({})",
                        item.inventory_id,
                        item.spine_skin
                    );
                }
                valid
            })
            .collect();
        if characters.is_empty() {
            return Err("No configured characters match this skeleton".into());
        }
        let current_character = characters
            .iter()
            .position(|c| c.spine_skin == skin)
            .unwrap_or(0);
        let languages: Translations = read("languages")?;
        let available_languages = crate::i18n::LANGUAGES
            .iter()
            .map(|(id, _)| (*id).to_owned())
            .collect::<Vec<_>>();
        let language = "english".to_owned();
        let (mut names, mut descriptions) = (HashMap::new(), HashMap::new());
        for (key, translations) in languages {
            if let Some(id) = key.strip_prefix("Item.").or_else(|| {
                key.strip_prefix("Pickup.")
                    .filter(|id| id.starts_with("Gun"))
            }) {
                names.insert(id.to_owned(), translations);
            } else if let Some(description) = key.strip_prefix("ItemDescrip.") {
                descriptions.insert(description.to_owned(), translations);
            }
        }
        let Catalog {
            items,
            equipment_catalog,
            library,
            dlc_atlases,
        } = Catalog::load()?;
        tracing::info!(
            "Wardrobe loaded: {} characters; {} cosmetic items",
            characters.len(),
            items.iter().map(Vec::len).sum::<usize>()
        );
        let mut equipment = EquipmentData::default();
        equipment_catalog.initialize_loadout(&mut equipment);
        equipment.weapon = equipment_catalog
            .configured_melee(&equipment)
            .map(str::to_owned);
        equipment.emote = Some(equipment_catalog.configured_emote(&equipment).to_owned());
        Ok(Self {
            characters: Arc::new(characters),
            items,
            library,
            dlc_atlases,
            selected: [0; 5],
            category: 0,
            current_character,
            custom_skin: None,
            data,
            atlas,
            visible: vec![],
            hidden: vec![],
            names: Arc::new(names),
            descriptions: Arc::new(descriptions),
            language,
            available_languages: Arc::new(available_languages),
            equipment_catalog,
            equipment,
            action: Action::Idle,
            umbrella_atlas: Arc::new(
                Atlas::new_from_file(crate::assets::UMBRELLA_ATLAS)
                    .map_err(|e| format!("Umbrella atlas: {e:?}"))?,
            ),
        })
    }

    /// Only immutable catalogs and original attachments are shared. Each entity
    /// owns its selected items, custom skin, visibility and animation mode.
    pub fn fork(&self) -> Self {
        Self {
            characters: self.characters.clone(),
            items: self.items.clone(),
            selected: self.selected,
            category: self.category,
            current_character: self.current_character,
            custom_skin: None,
            data: self.data.clone(),
            atlas: self.atlas.clone(),
            visible: vec![],
            hidden: vec![],
            names: self.names.clone(),
            descriptions: self.descriptions.clone(),
            language: self.language.clone(),
            available_languages: self.available_languages.clone(),
            equipment_catalog: self.equipment_catalog.clone(),
            equipment: self.equipment.clone(),
            action: self.action,
            umbrella_atlas: self.umbrella_atlas.clone(),
            library: self.library.clone(),
            dlc_atlases: self.dlc_atlases.clone(),
        }
    }

    pub fn item_name(&self, category: usize) -> &str {
        if self.selected[category] == 0 {
            self.none_name()
        } else {
            let id = &self.items[category][self.selected[category]].inventory_id;
            self.display_name(id)
        }
    }

    pub fn character_name(&self) -> &str {
        let id = &self.characters[self.current_character].inventory_id;
        self.display_name(id)
    }

    /// The original game's animated items opt into the shared cosmetics clip.
    pub fn uses_cosmetics_animation(&self) -> bool {
        self.selected
            .iter()
            .enumerate()
            .any(|(category, selected)| self.items[category][*selected].use_cosmetics_anim_track)
            || (self.action.weapons_visible()
                && self
                    .equipment_catalog
                    .weapon(&self.equipment)
                    .is_some_and(|weapon| weapon.use_cosmetics_anim_track))
            || (self.action.umbrella_visible()
                && self.equipment_catalog.umbrellas.iter().any(|item| {
                    Some(item.inventory_id.as_str()) == self.equipment.umbrella.as_deref()
                        && item.use_cosmetics_anim_track
                }))
    }

    /// Build before applying: an invalid combination cannot damage the active appearance.
    pub fn apply(&mut self, controller: &mut SkeletonController) -> Result<(), String> {
        let character = &self.characters[self.current_character];
        let base = self
            .data
            .find_skin(&character.spine_skin)
            .ok_or("Missing character skin")?;
        let mut skin = Skin::new("wardrobe_custom");
        // AddSkin shares original character meshes, preserving their deform attachments.
        unsafe {
            skin.add_skin(&base);
        }
        let mut visible = vec![];
        let mut hidden = vec![];
        let mut parts = vec![];
        for (category, selected) in self.selected.iter().enumerate() {
            let item = &self.items[category][*selected];
            if item.hide_hair1 {
                hidden.push("hair".to_owned());
            }
            if item.hide_hair2 {
                hidden.push("hair2".to_owned());
            }
            parts.extend(item.spine_parts.iter().cloned().map(|p| (p, 0)));
        }
        parts.extend(
            self.equipment_catalog
                .weapon_parts(&self.equipment)
                .into_iter()
                .map(|p| (p, 1)),
        );
        if let Some(item) = self
            .equipment_catalog
            .umbrellas
            .iter()
            .find(|u| Some(u.inventory_id.as_str()) == self.equipment.umbrella.as_deref())
        {
            parts.extend(item.spine_parts.iter().cloned().map(|p| (p, 2)));
        }
        for (part, visibility) in &parts {
            let source = if part.skin == "#BASE_ANIMAL" {
                &character.spine_base_skin
            } else {
                &part.skin
            };
            let region = if character.needs_cut_hats && part.region_cut.is_some() {
                part.region_cut.as_deref().unwrap()
            } else if character.custom_shia_headband && part.region == "costumes/hat/headband_shia"
            {
                "costumes/hat/earband"
            } else {
                &part.region
            };
            let slot = self
                .data
                .find_slot(&part.slot)
                .ok_or_else(|| format!("Missing slot {}", part.slot))?;
            let slot_index = slot.index() as i32;
            let source = self
                .data
                .find_skin(source)
                .or_else(|| self.data.find_skin("default"))
                .ok_or("Missing template skin")?;
            let template_name = CString::new(part.template.as_str()).map_err(|e| e.to_string())?;
            let region_name = CString::new(region).map_err(|e| e.to_string())?;
            let alternate = region
                .strip_prefix("weapons/")
                .map(|key| format!("extras/{key}"));
            let main_region = self.atlas.find_region(region).or_else(|| {
                alternate
                    .as_deref()
                    .and_then(|name| self.atlas.find_region(name))
            });
            let external = main_region.is_none() && *visibility == 2;
            let atlas_region = main_region
                .or_else(|| {
                    self.dlc_atlases
                        .iter()
                        .find_map(|atlas| atlas.find_region(region))
                })
                .or_else(|| {
                    if external {
                        self.umbrella_atlas
                            .find_region(region.rsplit('/').next().unwrap_or(region))
                    } else {
                        None
                    }
                })
                .ok_or_else(|| format!("Missing atlas region {region}"))?;
            if let Some(variants) = self.library.shapes.get(&part.template) {
                let shape = variants
                    .get(&character.spine_base_skin)
                    .unwrap_or(&variants["default"]);
                shape.attach(
                    &self.data,
                    &mut skin,
                    slot_index,
                    &region_name,
                    atlas_region.c_ptr(),
                )?;
                visible.push((part.slot.clone(), region.to_owned(), *visibility));
                continue;
            }
            // All pointers originate from data/atlas held by this wardrobe. Skin owns
            // copies through Spine's refcount; no original attachment is mutated.
            unsafe {
                let mut template =
                    spSkin_getAttachment(source.c_ptr(), slot_index, template_name.as_ptr());
                if template.is_null()
                    && let Some(default) = self.data.find_skin("default")
                {
                    template =
                        spSkin_getAttachment(default.c_ptr(), slot_index, template_name.as_ptr());
                }
                if template.is_null() {
                    return Err(format!(
                        "Missing template {} in {}",
                        part.template, part.slot
                    ));
                }
                remap(
                    &mut skin,
                    slot_index,
                    &region_name,
                    template,
                    atlas_region.c_ptr(),
                    external,
                )?;
                visible.push((part.slot.clone(), region.to_owned(), *visibility));
                let front = format!("{}_front", part.slot);
                if let Some(front_slot) = self.data.find_slot(&front) {
                    match part.include_front {
                        Some(true) => {
                            // Front sleeves have their own weighted mesh and deform
                            // timeline. A back-slot clone keeps the wrong weights even
                            // when installed in the front slot (vertices use bone indices,
                            // not the destination slot's bone).
                            let mut front_template = spSkin_getAttachment(
                                source.c_ptr(),
                                front_slot.index() as i32,
                                template_name.as_ptr(),
                            );
                            if front_template.is_null()
                                && let Some(default) = self.data.find_skin("default")
                            {
                                front_template = spSkin_getAttachment(
                                    default.c_ptr(),
                                    front_slot.index() as i32,
                                    template_name.as_ptr(),
                                );
                            }
                            // Region-only templates without a front counterpart retain
                            // the historical fallback; weighted meshes must use the
                            // slot-specific template whenever one exists.
                            if front_template.is_null() {
                                front_template = template;
                            }
                            remap(
                                &mut skin,
                                front_slot.index() as i32,
                                &region_name,
                                front_template,
                                atlas_region.c_ptr(),
                                external,
                            )?;
                            visible.push((front, region.to_owned(), *visibility));
                        }
                        Some(false) => hidden.push(front),
                        None => {}
                    }
                }
            }
        }
        // Old skin remains alive while Spine swaps attachments. Retain the new skin
        // ourselves so set_skin does not deep-copy character-specific deform meshes.
        unsafe {
            controller.skeleton.set_skin_unchecked(&skin);
        }
        controller.skeleton.set_slots_to_setup_pose();
        self.custom_skin = Some(skin);
        self.visible = visible;
        self.hidden = hidden;
        controller.update(0.0, Physics::Reset);
        self.apply_visibility(controller);
        Ok(())
    }

    pub fn apply_visibility(&self, controller: &mut SkeletonController) {
        for (slot, attachment, group) in &self.visible {
            let show = match group {
                1 => self.action.weapons_visible(),
                2 => self.action.umbrella_visible(),
                _ => true,
            };
            if !show {
                controller.skeleton.set_attachment(slot, None);
                continue;
            }
            // Avoid resetting deform buffers when the attachment is already active.
            let active = controller
                .skeleton
                .find_slot(slot)
                .and_then(|s| s.attachment().map(|a| a.c_ptr()));
            let desired = controller
                .skeleton
                .get_attachment_for_slot_name(slot, attachment);
            if active != desired.as_ref().map(|a| a.c_ptr()) {
                controller.skeleton.set_attachment(slot, Some(attachment));
            }
        }
        for slot in &self.hidden {
            controller.skeleton.set_attachment(slot, None);
        }
    }
}

/// Mirrors Unity's Copy + Region + UpdateRegion, including the renderer's atlas pointer.
unsafe fn remap(
    skin: &mut Skin,
    slot: i32,
    name: &CString,
    template: *mut spAttachment,
    region: *mut spAtlasRegion,
    linked: bool,
) -> Result<(), String> {
    unsafe {
        let kind = (*template).type_0;
        if kind != SP_ATTACHMENT_REGION
            && kind != SP_ATTACHMENT_MESH
            && kind != SP_ATTACHMENT_LINKED_MESH
        {
            return Err(format!("Unsupported cosmetic template type {kind}"));
        }
        let copy = if linked && kind != SP_ATTACHMENT_REGION {
            spMeshAttachment_newLinkedMesh(template.cast()).cast()
        } else {
            spAttachment_copy(template)
        };
        if copy.is_null() {
            return Err("Failed to copy cosmetic attachment".into());
        }
        if kind == SP_ATTACHMENT_REGION {
            let attachment = copy.cast::<spRegionAttachment>();
            (*attachment).region = region.cast::<spTextureRegion>();
            (*attachment).rendererObject = region.cast();
            spRegionAttachment_updateRegion(attachment);
        } else {
            let attachment = copy.cast::<spMeshAttachment>();
            // A deep copy has a new identity. Keep the source's deform timeline
            // association while retaining private geometry/UVs for each entity.
            (*attachment).super_0.timelineAttachment = (*template.cast::<spMeshAttachment>())
                .super_0
                .timelineAttachment;
            (*attachment).region = region.cast::<spTextureRegion>();
            (*attachment).rendererObject = region.cast();
            spMeshAttachment_updateRegion(attachment);
        }
        spSkin_setAttachment(skin.c_ptr(), slot, name.as_ptr(), copy);
        Ok(())
    }
}

#[cfg(test)]
mod tests;

//! Appearance.

use super::*;

impl Character {
    pub(super) fn configure_cosmetics(&mut self) -> Result<(), String> {
        self.animation_runtime.configure_cosmetics(
            &mut self.controller,
            &mut self.animation,
            self.wardrobe.uses_cosmetics_animation(),
        )
    }

    pub(super) fn configure_pet(&mut self, force: bool) -> Result<(), String> {
        let catalog = &self.wardrobe.equipment_catalog;
        let Some(pet) = catalog.pet(&self.wardrobe.equipment) else {
            self.pet_signature.clear();
            self.animation.pet_animation = None;
            return Ok(());
        };
        let emote = catalog.emote(&self.wardrobe.equipment);
        let has_emote = self
            .animation
            .tracks
            .iter()
            .any(|t| t.token.starts_with("emotes/"));
        let base = if pet.anim_type == 1 {
            "chicken"
        } else {
            "mini-quadruped"
        };
        let sleep = has_emote
            && emote.is_some_and(|e| matches!(e.id.as_str(), "EmoteNoddingOff" | "EmoteSleep"));
        let clip = if let Some(clip) = emote
            .and_then(|e| e.pet_anim.as_deref())
            .filter(|clip| has_emote && !clip.is_empty())
        {
            clip
        } else if sleep {
            "sleep"
        } else {
            "idle"
        };
        let mut animation = format!("{base}/{clip}");
        if self.assets.pet_data.find_animation(&animation).is_none() {
            animation = format!("{base}/idle");
        }
        if force
            && self
                .animation
                .pet_animation
                .as_ref()
                .is_some_and(|saved| saved.clip != animation)
        {
            return Err("Saved pet animation does not match equipment".into());
        }
        let signature = format!("{}@{animation}", pet.skin);
        if !force && self.pet_signature == signature {
            return Ok(());
        }
        self.pet
            .skeleton
            .set_skin_by_name(&pet.skin)
            .map_err(|e| format!("{e:?}"))?;
        self.pet.skeleton.set_to_setup_pose();
        self.pet.animation_state.clear_tracks();
        let mut entry = self
            .pet
            .animation_state
            .set_animation_by_name(0, &animation, true)
            .map_err(|e| format!("{e:?}"))?;
        if force
            && let Some(saved) = self
                .animation
                .pet_animation
                .as_ref()
                .filter(|p| p.clip == animation)
        {
            entry.set_track_time(saved.time);
        }
        entry.set_mix_duration(0.0);
        self.pet_signature = signature;
        Ok(())
    }
}

impl Character {
    pub fn set_language(&mut self, language: &str) {
        self.wardrobe.language = language.to_owned();
    }

    pub fn choose(&mut self, category: Option<usize>, index: usize) {
        let old_character = self.wardrobe.current_character;
        let old_selected = self.wardrobe.selected;
        if let Some(category) = category {
            if index >= self.wardrobe.items[category].len() {
                return;
            }
            self.wardrobe.selected[category] = index;
            self.wardrobe.category = category;
        } else {
            if index >= self.wardrobe.characters.len() {
                return;
            }
            self.wardrobe.current_character = index;
        }
        if let Err(error) = self.wardrobe.apply(&mut self.controller) {
            self.wardrobe.current_character = old_character;
            self.wardrobe.selected = old_selected;
            tracing::warn!("Cannot apply selection: {error}");
        }
        if let Err(error) = self.configure_cosmetics() {
            tracing::warn!("Cannot animate outfit: {error}");
        }
        self.update(0.0);
    }
}

impl Character {
    pub fn name(&self) -> &str {
        self.wardrobe.character_name()
    }

    pub fn skin_name(&self) -> &str {
        &self.wardrobe.characters[self.wardrobe.current_character].spine_skin
    }

    pub fn wardrobe(&self) -> &Wardrobe {
        &self.wardrobe
    }

    pub fn select_wardrobe_category(&mut self, category: usize) {
        if category < self.wardrobe.items.len() {
            self.wardrobe.category = category;
        }
    }

    pub fn cycle_outfit(&mut self, direction: isize) {
        let category = self.wardrobe.category;
        let previous = self.wardrobe.selected[category];
        let count = self.wardrobe.items[category].len();
        for offset in 1..=count {
            self.wardrobe.selected[category] = (previous as isize + direction * offset as isize)
                .rem_euclid(count as isize) as usize;
            match self.wardrobe.apply(&mut self.controller) {
                Ok(()) => {
                    if let Err(error) = self.configure_cosmetics() {
                        tracing::warn!("Cannot animate outfit: {error}");
                    }
                    self.update(0.0);
                    tracing::info!(
                        "Equipped {}: {}",
                        crate::wardrobe::CATEGORIES[category],
                        self.wardrobe.item_name(category)
                    );
                    return;
                }
                Err(error) => tracing::warn!(
                    "Skipping incompatible item {}: {error}",
                    self.wardrobe.items[category][self.wardrobe.selected[category]].inventory_id
                ),
            }
        }
        self.wardrobe.selected[category] = previous;
    }

    pub fn clear_outfit(&mut self) {
        let previous = self.wardrobe.selected;
        self.wardrobe.selected = [0; 5];
        if let Err(error) = self.wardrobe.apply(&mut self.controller) {
            self.wardrobe.selected = previous;
            tracing::error!("Cannot clear outfit: {error}");
        }
        if let Err(error) = self.configure_cosmetics() {
            tracing::warn!("Cannot animate outfit: {error}");
        }
        self.update(0.0);
    }

    pub fn animation_name(&self) -> &str {
        self.animation.action.label()
    }

    pub fn animation_count(&self) -> usize {
        Action::ALL.len()
    }

    pub fn animation_index(&self) -> usize {
        Action::ALL
            .iter()
            .position(|a| *a == self.animation.action)
            .unwrap_or(0)
            + 1
    }

    pub fn set_action(&mut self, action: Action) {
        let old = self.animation.clone();
        self.animation = AnimationData::preset(action);
        self.animation.cosmetics_time = old.cosmetics_time;
        if let Err(error) = self.configure_animation(true) {
            self.animation = old;
            if let Err(rollback) = self.configure_animation(true) {
                tracing::error!("Cannot restore action: {rollback}");
            }
            tracing::warn!("Cannot set action: {error}");
        }
        self.update(0.0);
    }
    pub fn choose_equipment(&mut self, category: usize, index: usize) -> Result<(), String> {
        let previous = self.wardrobe.equipment.clone();
        self.wardrobe
            .equipment_catalog
            .choose(&mut self.wardrobe.equipment, category, index);
        let result = self
            .wardrobe
            .apply(&mut self.controller)
            .and_then(|_| self.configure_animation(false));
        if let Err(error) = result {
            self.wardrobe.equipment = previous;
            self.wardrobe.apply(&mut self.controller)?;
            self.configure_animation(false)?;
            return Err(error);
        }
        self.update(0.0);
        Ok(())
    }
    /// Preview is a separate entity. These selections only drive its try-on pose.
    pub fn preview_category(&mut self, category: usize) {
        use crate::equipment::CategoryKind;
        let catalog = self.wardrobe.equipment_catalog.clone();
        let Some(c) = catalog.categories.get(category) else {
            return;
        };
        let equipment = &mut self.wardrobe.equipment;
        let action = match c.kind {
            CategoryKind::Weapon => {
                let selected = catalog.selected(equipment, category);
                equipment.weapon = c.entries[selected]
                    .weapon
                    .map(|w| catalog.weapons[w].id.clone());
                Action::Idle
            }
            CategoryKind::Emote => {
                equipment.emote = Some(catalog.configured_emote(equipment).to_owned());
                Action::Emote
            }
            CategoryKind::Umbrella => Action::Umbrella,
            CategoryKind::Pet => Action::Idle,
        };
        if let Err(error) = self.wardrobe.apply(&mut self.controller) {
            tracing::warn!("Cannot preview equipment: {error}");
        }
        self.set_action(action);
    }

    /// Copy appearance/configuration while retaining the booth's actual choices and tracks.
    pub fn apply_preview(&mut self, preview: &Character) -> Result<(), String> {
        let before = self.data();
        let mut equipment = preview.wardrobe.equipment.clone();
        equipment.weapon = before.equipment.weapon.clone();
        equipment.emote = before.equipment.emote.clone();
        if self.wardrobe.current_character == preview.wardrobe.current_character
            && self.wardrobe.selected == preview.wardrobe.selected
            && self.wardrobe.equipment == equipment
            && self.level == preview.level
        {
            return Ok(());
        }
        // A held melee slot follows its configured appearance without selecting that slot.
        if self
            .wardrobe
            .equipment_catalog
            .weapon(&before.equipment)
            .is_some_and(|weapon| weapon.weapon_class == "Melee")
        {
            equipment.weapon = self
                .wardrobe
                .equipment_catalog
                .configured_melee(&equipment)
                .map(str::to_owned);
        }
        self.wardrobe.current_character = preview.wardrobe.current_character;
        self.wardrobe.selected = preview.wardrobe.selected;
        self.wardrobe.equipment = equipment;
        self.level = preview.level;
        let result = self
            .wardrobe
            .apply(&mut self.controller)
            .and_then(|_| self.configure_animation(false));
        if let Err(error) = result {
            self.restore(&before, self.placement.clone())?;
            return Err(error);
        }
        self.update(0.0);
        Ok(())
    }

    pub fn use_weapon(&mut self, id: Option<&str>) -> Result<(), String> {
        let catalog = &self.wardrobe.equipment_catalog;
        if id.is_some_and(|id| {
            !catalog
                .booth_weapons(&self.wardrobe.equipment)
                .iter()
                .any(|e| e.id == id)
        }) {
            return Err("Weapon is not in the configured booth loadout".into());
        }
        let before = self.data();
        self.wardrobe.equipment.weapon = id.map(str::to_owned);
        if !self.animation.action.weapons_visible() {
            let paused = self.animation.paused;
            let cosmetics_time = self.animation.cosmetics_time;
            self.animation = AnimationData::preset(Action::Idle);
            self.animation.paused = paused;
            self.animation.cosmetics_time = cosmetics_time;
        }
        let result = self
            .wardrobe
            .apply(&mut self.controller)
            .and_then(|_| self.configure_animation(false));
        if let Err(error) = result {
            self.restore(&before, self.placement.clone())?;
            return Err(error);
        }
        self.update(0.0);
        Ok(())
    }

    pub fn use_emote(&mut self, id: &str) -> Result<(), String> {
        if !self
            .wardrobe
            .equipment_catalog
            .emotes
            .iter()
            .any(|emote| emote.id == id)
        {
            return Err("Unknown booth emote".into());
        }
        let before = self.data();
        let paused = self.animation.paused;
        let cosmetics_time = self.animation.cosmetics_time;
        self.wardrobe.equipment.emote = Some(id.to_owned());
        self.animation = AnimationData::preset(Action::Emote);
        self.animation.paused = paused;
        self.animation.cosmetics_time = cosmetics_time;
        if let Err(error) = self.configure_animation(true) {
            self.restore(&before, self.placement.clone())?;
            return Err(error);
        }
        self.update(0.0);
        Ok(())
    }
}

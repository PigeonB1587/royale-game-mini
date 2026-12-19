//! Loading.

use super::*;

impl Character {
    pub fn load(config: &'static CharacterConfig) -> Result<Self, String> {
        spine_renderer::init_texture_callbacks();

        let atlas = Arc::new(
            Atlas::new_from_file(config.atlas_path)
                .map_err(|e| format!("failed to load atlas '{}': {e:?}", config.atlas_path))?,
        );
        let premultiplied_alpha = atlas.pages().any(|page| page.pma());

        let skeleton_data = Arc::new(
            SkeletonBinary::new(atlas.clone())
                .read_skeleton_data_file(config.skeleton_path)
                .map_err(|e| {
                    format!("failed to load skeleton '{}': {e:?}", config.skeleton_path)
                })?,
        );

        if let Some(version) = skeleton_data.version()
            && !version.starts_with("4.2")
        {
            tracing::warn!(
                "'{}' was exported with Spine {version}, but this runtime supports 4.2",
                config.name
            );
        }

        let mut animation_state_data = AnimationStateData::new(skeleton_data.clone());
        // Same cross-fade duration as the Unity reference project.
        animation_state_data.set_default_mix(0.2);
        let animation_state_data = Arc::new(animation_state_data);
        let mut controller =
            SkeletonController::new(skeleton_data.clone(), animation_state_data.clone())
                .with_settings(SkeletonControllerSettings {
                    premultiplied_alpha,
                    cull_direction: CullDirection::CounterClockwise,
                    color_space: ColorSpace::SRGB,
                });

        let mut wardrobe = Wardrobe::load(
            skeleton_data.clone(),
            atlas,
            config.skin.unwrap_or("default"),
        )?;
        wardrobe.apply(&mut controller)?;

        let animation_names = usable_animations(&skeleton_data);
        let start_animation = config
            .animation
            .filter(|name| skeleton_data.find_animation(name).is_some())
            .map(str::to_owned)
            .or_else(|| pick_default_animation(&animation_names))
            .ok_or_else(|| format!("skeleton '{}' has no animations", config.name))?;

        controller
            .animation_state
            .set_animation_by_name(0, &start_animation, true)
            .map_err(|e| format!("failed to play animation '{start_animation}': {e:?}"))?;

        // Apply the initial pose so bounds can be measured.
        controller.update(0.0, Physics::Update);

        let renderables = controller.combined_renderables();
        let bounds = bounds_of(&renderables).unwrap_or(Bounds {
            min_x: skeleton_data.x(),
            min_y: skeleton_data.y(),
            max_x: skeleton_data.x() + skeleton_data.width(),
            max_y: skeleton_data.y() + skeleton_data.height(),
        });

        let pet_atlas = Arc::new(
            Atlas::new_from_file(crate::assets::PET_ATLAS)
                .map_err(|e| format!("Pet atlas: {e:?}"))?,
        );
        let pet_pma = pet_atlas.pages().any(|p| p.pma());
        let pet_data = Arc::new(
            SkeletonBinary::new(pet_atlas)
                .read_skeleton_data_file(crate::assets::PET_SKELETON)
                .map_err(|e| format!("Pet skeleton: {e:?}"))?,
        );
        let pet_state = Arc::new(AnimationStateData::new(pet_data.clone()));
        let assets = Arc::new(Assets {
            data: skeleton_data,
            state: animation_state_data,
            pet_data,
            pet_state,
            pet_pma,
        });
        let pet = Self::new_pet(&assets);
        let id = crate::persistence::new_id();

        let mut character = Self {
            config,
            controller,
            pet,
            preview_platform: None,
            renderer: None,
            bounds,
            animation_names: Arc::new(animation_names),
            wardrobe,
            assets,
            id: id.clone(),
            level: 0,
            animation: AnimationData::default(),
            placement: Placement {
                character_id: id,
                ..Default::default()
            },
            animation_runtime: AnimationRuntime::default(),
            pet_signature: String::new(),
        };
        character.configure_animation(true)?;
        Ok(character)
    }

    pub(super) fn new_pet(assets: &Assets) -> SkeletonController {
        SkeletonController::new(assets.pet_data.clone(), assets.pet_state.clone()).with_settings(
            SkeletonControllerSettings {
                premultiplied_alpha: assets.pet_pma,
                cull_direction: CullDirection::CounterClockwise,
                color_space: ColorSpace::SRGB,
            },
        )
    }

    pub fn duplicate(&self) -> Result<Self, String> {
        let mut placement = self.placement.clone();
        let id = crate::persistence::new_id();
        placement.character_id = id.clone();
        self.copy_entity(id, placement, self.animation.clone())
    }

    pub(crate) fn refreshed(&self, catalog: &crate::wardrobe::Catalog) -> Result<Self, String> {
        self.copy_with_wardrobe(
            self.id.clone(),
            self.placement.clone(),
            self.animation.clone(),
            self.wardrobe.refreshed(catalog),
        )
    }

    fn copy_entity(
        &self,
        id: String,
        placement: Placement,
        animation: AnimationData,
    ) -> Result<Self, String> {
        self.copy_with_wardrobe(id, placement, animation, self.wardrobe.fork())
    }

    fn copy_with_wardrobe(
        &self,
        id: String,
        placement: Placement,
        animation: AnimationData,
        mut wardrobe: Wardrobe,
    ) -> Result<Self, String> {
        wardrobe.action = animation.action;
        let mut controller =
            SkeletonController::new(self.assets.data.clone(), self.assets.state.clone())
                .with_settings(self.controller.settings.clone());
        wardrobe.apply(&mut controller)?;
        let mut result = Self {
            config: self.config,
            controller,
            pet: Self::new_pet(&self.assets),
            preview_platform: None,
            renderer: None,
            bounds: self.bounds,
            animation_names: self.animation_names.clone(),
            wardrobe,
            assets: self.assets.clone(),
            id,
            level: self.level,
            animation,
            placement,
            animation_runtime: AnimationRuntime::default(),
            pet_signature: String::new(),
        };
        result.configure_animation(true)?;
        result.update(0.0);
        Ok(result)
    }

    pub(super) fn renderer(&mut self) -> &mut SpineRenderer {
        self.renderer.get_or_insert_with(|| {
            SpineRenderer::new(
                self.controller.settings.premultiplied_alpha,
                self.config.backface_culling,
            )
        })
    }

    /// Preview shares appearance/resources, never scene transforms or playback.
    pub fn preview_copy(&self) -> Result<Self, String> {
        let id = crate::persistence::new_id();
        let placement = Placement {
            character_id: id.clone(),
            ..Placement::default()
        };
        let mut preview = self.copy_entity(id, placement, AnimationData::preset(Action::Idle))?;
        let atlas = Arc::new(
            Atlas::new_from_file(crate::assets::PLATFORM_ATLAS)
                .map_err(|e| format!("Preview platform atlas: {e:?}"))?,
        );
        let pma = atlas.pages().any(|p| p.pma());
        let data = Arc::new(
            SkeletonBinary::new(atlas)
                .read_skeleton_data_file(crate::assets::PLATFORM_SKELETON)
                .map_err(|e| format!("Preview platform skeleton: {e:?}"))?,
        );
        let state = Arc::new(AnimationStateData::new(data.clone()));
        let mut platform =
            SkeletonController::new(data, state).with_settings(SkeletonControllerSettings {
                premultiplied_alpha: pma,
                cull_direction: CullDirection::CounterClockwise,
                color_space: ColorSpace::SRGB,
            });
        platform
            .animation_state
            .set_animation_by_name(0, "idle", true)
            .map_err(|e| format!("Preview platform animation: {e:?}"))?;
        platform.update(0.0, Physics::Update);
        preview.preview_platform = Some(platform);
        Ok(preview)
    }

    pub(crate) fn lab_preview_copy(&self) -> Result<Self, String> {
        // The Unity lab previews the animal itself, never the saved loadout.
        let id = crate::persistence::new_id();
        let placement = Placement {
            character_id: id.clone(),
            ..Placement::default()
        };
        let mut animation = AnimationData::preset(Action::Emote);
        animation.tracks = vec![crate::model::TrackData {
            token: "menu/lab_idle".into(),
            ..Default::default()
        }];
        let mut wardrobe = self.wardrobe.fork();
        wardrobe.selected = [0; 5];
        wardrobe.equipment = Default::default();
        let mut lab = self.copy_with_wardrobe(id, placement, animation, wardrobe)?;
        lab.level = 0;
        Ok(lab)
    }

    pub(crate) fn preview_renderables(&mut self) -> Vec<SkeletonCombinedRenderable> {
        let mut parts = self.startup_renderables(true);
        if let Some(platform) = &mut self.preview_platform {
            parts.extend(platform.combined_renderables());
        }
        parts
    }
}

//! Storage.

use super::*;

impl Booth {
    pub fn save(&self) -> Result<(), String> {
        let (characters, scene) = self.snapshot();
        crate::persistence::save(&self.save_directory, &characters, &scene)
    }
    fn snapshot(&self) -> (CharacterFile, SceneFile) {
        let revision = crate::persistence::new_id();
        let count = self.active_count();
        let characters = CharacterFile {
            format_version: FORMAT_VERSION,
            revision: revision.clone(),
            characters: self
                .characters
                .iter()
                .take(count)
                .map(Character::data)
                .collect(),
        };
        let scene = SceneFile {
            format_version: FORMAT_VERSION,
            revision,
            background: self.backgrounds[self.background].img.clone(),
            watermark: self.watermark,
            transparent: self.transparent,
            selected_character: self.selected().map(|c| c.id.clone()),
            placements: self
                .characters
                .iter()
                .take(count)
                .map(|c| c.placement.clone())
                .collect(),
        };
        (characters, scene)
    }
    pub fn load(&mut self) -> Result<(), String> {
        let (characters, scene) = crate::persistence::load(&self.save_directory)?;
        self.restore_scene(characters, scene)
    }
    pub(crate) fn restore_scene(
        &mut self,
        characters: CharacterFile,
        scene: SceneFile,
    ) -> Result<(), String> {
        crate::model::validate_pair(&characters, &scene)?;
        let background = self
            .backgrounds
            .iter()
            .position(|b| b.img == scene.background)
            .ok_or("Saved background is unavailable")?;
        let template = self.characters.first().ok_or("No character template")?;
        let mut restored = Vec::new();
        for p in scene.placements {
            let data = characters
                .characters
                .iter()
                .find(|c| c.id == p.character_id)
                .ok_or("Missing character reference")?;
            let mut character = template.duplicate()?;
            character.restore(data, p)?;
            character.set_language(&self.language);
            restored.push(character);
        }
        let selected = scene
            .selected_character
            .as_ref()
            .and_then(|id| restored.iter().position(|c| c.id == *id));
        // Stage the complete runtime before replacing the current scene.
        if restored.is_empty() {
            // An empty project still needs an off-scene template. Never keep
            // the previous project's appearance or equipment in that template.
            let mut character = template.duplicate()?;
            let mut data = self.default_character.clone();
            data.id = crate::persistence::new_id();
            character.restore(
                &data,
                crate::model::Placement {
                    character_id: data.id.clone(),
                    ..Default::default()
                },
            )?;
            character.set_language(&self.language);
            restored.push(character);
            self.characters = restored;
            self.selected = None;
        } else {
            self.characters = restored;
            self.selected = selected.or(Some(0));
        }
        self.switch_background(background);
        self.watermark = scene.watermark;
        self.transparent = scene.transparent && self.backgrounds[background].transparency_option;
        Ok(())
    }
}

impl Booth {
    pub fn project_directory(&self) -> Result<PathBuf, String> {
        self.project
            .as_ref()
            .map(|p| p.directory())
            .ok_or_else(|| "Create or open a project first".into())
    }
    pub(crate) fn project_snapshot(&mut self, ratio: &str) -> Result<Snapshot, String> {
        let mut project = self
            .project
            .clone()
            .ok_or("Create or open a project first")?;
        if !crate::project::RATIOS.contains(&ratio) {
            return Err("Invalid canvas ratio".into());
        }
        project.canvas_ratio = ratio.into();
        project.character_count = self.active_count();
        project.updated_at =
            chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let (w, h) = ratio.split_once(':').ok_or("Invalid canvas ratio")?;
        let (w, h): (u32, u32) = (
            w.parse().map_err(|_| "Invalid ratio")?,
            h.parse().map_err(|_| "Invalid ratio")?,
        );
        let longest = w.max(h);
        let (width, height) = (480 * w / longest, 480 * h / longest);
        // Render an overview, not an export: the green-screen background stays
        // visible even when transparent output is enabled. No GUI is rendered.
        let previous_target = self.target.clone();
        let rendered = self.render(width, height, false);
        let image = rendered
            .as_ref()
            .ok()
            .map(|_| self.target.texture.get_texture_data());
        self.target = previous_target;
        set_default_camera();
        rendered?;
        let image = image.ok_or("Cannot render project overview")?;
        let (characters, scene) = self.snapshot();
        Ok(Snapshot {
            project,
            characters,
            scene,
            width,
            height,
            pixels: image.bytes,
        })
    }
}
pub(crate) struct Snapshot {
    pub project: crate::project::Project,
    characters: CharacterFile,
    scene: SceneFile,
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}
impl Snapshot {
    pub fn write(
        self,
        fresh: bool,
        export: Option<&Path>,
    ) -> Result<crate::project::Project, String> {
        let directory = self.project.directory();
        if fresh {
            std::fs::create_dir_all(crate::project::ROOT).map_err(|e| e.to_string())?;
            std::fs::create_dir(&directory).map_err(|e| e.to_string())?;
        }
        let result = self.persist(export);
        if result.is_err()
            && fresh
            && let Err(e) = std::fs::remove_dir_all(&directory)
        {
            tracing::warn!("Cannot clean {}: {e}", directory.display());
        }
        result
    }
    fn persist(self, export: Option<&Path>) -> Result<crate::project::Project, String> {
        let Self {
            project,
            characters,
            scene,
            width,
            height,
            mut pixels,
        } = self;
        let directory = project.directory();
        for folder in ["photos", "gifs"] {
            std::fs::create_dir_all(directory.join(folder)).map_err(|e| e.to_string())?;
        }
        let path = export.map(crate::project::export_path).transpose()?;
        if path
            .as_ref()
            .is_some_and(|p| std::fs::symlink_metadata(p).is_ok())
        {
            return Err("导出文件已存在，请更换路径".into());
        }

        let stride = width as usize * 4;
        for y in 0..height as usize / 2 {
            let (top, bottom) = pixels.split_at_mut((height as usize - 1 - y) * stride);
            top[y * stride..(y + 1) * stride].swap_with_slice(&mut bottom[..stride]);
        }
        let pending = directory.join("thumbnail.pending.png");
        image::save_buffer(&pending, &pixels, width, height, image::ColorType::Rgba8)
            .map_err(|e| e.to_string())?;
        std::fs::OpenOptions::new()
            .write(true)
            .open(&pending)
            .and_then(|file| file.sync_all())
            .map_err(|e| e.to_string())?;
        crate::persistence::save(&directory, &characters, &scene)?;
        project.write().map_err(|e| format!("Scene data saved, but project details could not be updated: {e}. Retry Save project before leaving."))?;
        std::fs::rename(pending, directory.join("thumbnail.png")).map_err(|e| {
            format!(
                "Project saved, but its overview could not be updated: {e}. Retry Save project."
            )
        })?;
        if let Some(path) = path {
            crate::project::ProjectFile::new(&project, characters, scene)
                .write_new(&path)
                .map_err(|e| format!("项目已保存，导出失败 {e}"))?;
        }
        Ok(project)
    }
}
impl Booth {
    pub(crate) fn fresh(&self, name: &str) -> Result<Self, String> {
        let project = crate::project::Project::new(name)?;
        let mut character = self.characters[0].duplicate()?;
        let mut data = self.default_character.clone();
        data.id = crate::persistence::new_id();
        character.restore(
            &data,
            crate::model::Placement {
                character_id: data.id.clone(),
                ..Default::default()
            },
        )?;
        let mut fresh = Self::new(character)?;
        fresh.default_character = self.default_character.clone();
        fresh.render_options = self.render_options;
        fresh.set_language(self.language.clone());
        fresh.project = Some(project);
        Ok(fresh)
    }
}

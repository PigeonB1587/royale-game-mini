use super::super::{hub::Library, jobs::Done, studio::Studio};
use super::*;
use crate::i18n::{Key, tr};
use crate::project::{self, Project, ProjectFile};
use std::{path::PathBuf, time::Instant};
impl App {
    pub(super) fn change_dlc(&mut self, change: crate::dlc_io::Change) -> Result<(), String> {
        self.job.start(tr(Key::Dlc), move || {
            crate::dlc_io::change(change).map_err(|e| e.to_string())?;
            crate::wardrobe::Catalog::load().map(Done::Dlc)
        })?;
        Ok(())
    }
    pub(in crate::gui) fn refresh(&mut self) -> Result<(), String> {
        self.last_click = None;
        self.job.read(tr(Key::LoadingProjects), || {
            project::list().map(Done::Library)
        })?;
        self.hub.library = Library::Loading;
        self.offsets.set(List::Projects, 0);
        Ok(())
    }
    pub(super) fn select(&mut self, i: usize) -> Result<(), String> {
        self.hub.index = i;
        if self
            .last_click
            .is_some_and(|(j, t)| i == j && t.elapsed().as_millis() < 380)
        {
            return self.open();
        }
        self.last_click = Some((i, Instant::now()));
        Ok(())
    }
    pub(super) fn open(&mut self) -> Result<(), String> {
        let id = self
            .hub
            .current()
            .ok_or(tr(Key::SelectAProject))?
            .id
            .clone();
        self.job.read(tr(Key::OpenProject), move || {
            let p = Project::read(&id)?;
            let (characters, scene) = crate::persistence::load(&p.directory())?;
            Ok(Done::Open(p, characters, scene))
        })?;
        Ok(())
    }
    pub(super) fn leave(&mut self) -> Result<(), String> {
        if self.quitting {
            self.exit = true;
            return Ok(());
        }
        self.screen = Screen::Hub;
        self.modal = Modal::Closed;
        self.refresh()
    }
    pub(super) fn save(
        &mut self,
        b: &mut Booth,
        leave: bool,
        path: Option<PathBuf>,
    ) -> Result<(), String> {
        let snapshot = b.project_snapshot(RATIOS[self.studio.ratio])?;
        self.job.start(
            if path.is_some() {
                tr(Key::ExportProjectFile)
            } else {
                tr(Key::SaveProject)
            },
            move || {
                snapshot
                    .write(false, path.as_deref())
                    .map(|p| Done::Saved(p, leave))
            },
        )?;
        Ok(())
    }
    pub(super) fn prompt(&mut self, b: &Booth, p: Prompt) {
        let (title, caption, value) = match p {
            Prompt::Dlc => (tr(Key::ImportZip), tr(Key::ZipPath), String::new()),
            Prompt::Create => (
                tr(Key::NewProject),
                tr(Key::ProjectName),
                tr(Key::MyWork).to_owned(),
            ),
            Prompt::Import => (
                tr(Key::ImportProject),
                tr(Key::ProjectFilePath),
                String::new(),
            ),
            Prompt::Export => (
                tr(Key::ExportProjectFile),
                tr(Key::SavePath),
                b.project
                    .as_ref()
                    .map(|p| p.default_export_path().display().to_string())
                    .unwrap_or_default(),
            ),
            Prompt::Rename => (
                tr(Key::Rename),
                tr(Key::ProjectName),
                b.project
                    .as_ref()
                    .map(|p| p.name.clone())
                    .unwrap_or_default(),
            ),
            Prompt::Find => (
                tr(Key::SearchProjects),
                tr(Key::ProjectPrompt),
                self.hub.query.clone(),
            ),
            Prompt::Search => {
                let Screen::Wardrobe(s) = &self.screen else {
                    return;
                };
                (tr(Key::SearchItems), tr(Key::ItemPrompt), s.search.clone())
            }
        };
        self.input.open_with(title, caption, &value);
        self.pending = self.input.active().then_some(p);
    }
    pub(in crate::gui) fn submit(
        &mut self,
        b: &mut Booth,
        p: Prompt,
        text: String,
    ) -> Result<(), String> {
        match p {
            Prompt::Dlc => self.change_dlc(crate::dlc_io::Change::Import(text.trim().into()))?,
            Prompt::Create => self.create(b, &text, None)?,
            Prompt::Import => self.job.read(tr(Key::ImportProject), move || {
                ProjectFile::read(std::path::Path::new(text.trim())).map(Done::Import)
            })?,
            Prompt::Export => self.save(b, false, Some(text.trim().into()))?,
            Prompt::Rename => {
                let mut project = b.project.clone().ok_or(tr(Key::SelectAProject))?;
                project.name = project::clean_name(&text)?;
                self.job.start(tr(Key::Rename), move || {
                    project.write()?;
                    Ok(Done::Renamed(project))
                })?;
            }
            Prompt::Find => {
                self.hub.find(text);
                self.offsets.set(List::Projects, 0);
            }
            Prompt::Search => {
                if let Screen::Wardrobe(s) = &mut self.screen {
                    s.find(text);
                    self.offsets.set(List::Items, 0);
                    self.offsets.set(List::Animals, 0);
                }
            }
        }
        Ok(())
    }
    fn create(&mut self, b: &Booth, name: &str, file: Option<ProjectFile>) -> Result<(), String> {
        let mut fresh = b.fresh(name)?;
        let ratio = if let Some(file) = file {
            fresh.restore_scene(file.characters, file.scene)?;
            file.canvas_ratio
        } else {
            fresh.switch_background(0);
            RATIOS[0].into()
        };
        let snapshot = fresh.project_snapshot(&ratio)?;
        self.job.start(tr(Key::NewProject), move || {
            snapshot.write(true, None).map(Done::Created)
        })?;
        self.staged = Some(fresh);
        Ok(())
    }
    pub(in crate::gui) fn complete(&mut self, b: &mut Booth, result: Done) -> Result<(), String> {
        match result {
            Done::Dlc(catalog) => {
                b.characters = b
                    .characters
                    .iter()
                    .map(|c| c.refreshed(&catalog))
                    .collect::<Result<_, _>>()?;
                if matches!(self.screen, Screen::Wardrobe(_)) {
                    self.screen = Screen::Studio;
                }
                self.invalidate = true;
                notifications::success(tr(Key::DlcUpdated));
            }
            Done::Library(list) => self.hub.load(list, self.prefs.last_project.as_deref()),
            Done::Import(file) => self.create(b, &file.name.clone(), Some(file))?,
            Done::Created(p) => {
                *b = self.staged.take().ok_or(tr(Key::Unavailable))?;
                self.enter(b, p);
            }
            Done::Open(p, characters, scene) => {
                b.restore_scene(characters, scene)?;
                self.enter(b, p);
            }
            Done::Saved(p, leave) => {
                b.project = Some(p);
                self.modal = Modal::Closed;
                self.invalidate = true;
                notifications::success(tr(Key::ProjectSaved));
                if leave {
                    self.leave()?;
                }
            }
            Done::Renamed(p) => {
                b.project = Some(p);
                self.modal = Modal::Closed;
                notifications::success(tr(Key::ProjectRenamed));
            }
            Done::Output(path) => {
                notifications::success(format!("{}   {}", tr(Key::Exported), path.display()))
            }
        }
        Ok(())
    }
    fn enter(&mut self, b: &mut Booth, p: Project) {
        let ratio = RATIOS
            .iter()
            .position(|&r| r == p.canvas_ratio)
            .unwrap_or(0);
        self.studio = Studio {
            ratio,
            mode: match self.prefs.inspector_tab {
                2 => Mode::Capture,
                3 => Mode::Background,
                _ => Mode::Actors,
            },
            section: match self.prefs.inspector_tab {
                0 => Section::Transform,
                4 => Section::Pet,
                _ => Section::Motion,
            },
            ..Default::default()
        };
        self.prefs.last_project = Some(p.id.clone());
        b.save_directory = p.directory();
        b.project = Some(p);
        self.screen = Screen::Studio;
        self.modal = Modal::Closed;
        self.offsets = Offsets::default();
        self.offsets
            .set(List::Backgrounds, b.background.saturating_sub(1));
        self.offsets
            .set(List::Actors, b.selected.unwrap_or(0).saturating_sub(9) * 48);
        self.prepare = true;
        self.apply_preferences(b);
    }
}

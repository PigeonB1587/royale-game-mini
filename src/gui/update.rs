use super::{
    app::{App, Screen},
    frame::*,
    message::*,
    notifications, settings,
    style::Style,
};
use crate::i18n::{Key, tr};
use crate::{
    booth::{Booth, RenderOptions, perspective},
    model::{ReferenceFrame, Watermark},
    project::RATIOS,
};
mod output;
mod projects;

impl App {
    pub(super) fn update(&mut self, b: &mut Booth, msg: Msg, t: f32) -> Result<(), String> {
        if self.job.busy() || self.input.active() {
            return Ok(());
        }
        if self.studio.recorder.busy() {
            if matches!(msg, Msg::Back | Msg::Gif) {
                self.studio.recorder.cancel();
            }
            return Ok(());
        }
        match msg {
            Msg::Back
                if self.modal == Modal::Closed
                    && matches!(&self.screen, Screen::Wardrobe(s) if s.in_detail()) =>
            {
                if let Screen::Wardrobe(s) = &mut self.screen {
                    s.leave_detail()?;
                }
            }
            Msg::Back => self.back(),
            Msg::PickTint(hue, x, y) if self.modal == Modal::Color => {
                if let Some(c) = b.selected_mut() {
                    super::dialogs::tint::pick(
                        &mut c.placement.color,
                        &mut self.tint_memory,
                        hue,
                        x,
                        y,
                    );
                }
            }
            Msg::Dialog(m) => {
                if m == Modal::Color
                    && let Some(c) = b.selected()
                {
                    let [h, s, _] = super::dialogs::tint::hsv(c.placement.color, [0.; 2]);
                    self.tint_memory = [h, s];
                }
                if matches!(m, Modal::Settings(_)) && self.modal != m {
                    self.offsets.set(List::Settings, 0);
                }
                self.modal = m;
                self.offsets.set(List::Gear, 0);
            }
            Msg::Set(key) => {
                settings::change(&mut self.prefs, key, &self.languages);
                if key == Setting::EmoteSound && !self.prefs.emote_sound {
                    super::audio::stop_emote();
                }
                self.apply_preferences(b);
                if matches!(key, Setting::Language(_))
                    && let Screen::Wardrobe(style) = &mut self.screen
                {
                    style.set_language(&b.language);
                    self.offsets.set(List::Items, 0);
                    self.offsets.set(List::Animals, 0);
                }
            }
            Msg::Prompt(p) => self.prompt(b, p),
            Msg::Refresh => self.refresh()?,
            Msg::ProbeEncoder => self.studio.encoder.start(),
            Msg::ResetOutput => {
                let defaults = crate::preferences::Preferences::default();
                self.prefs.photo_longest = defaults.photo_longest;
                self.prefs.gif_longest = defaults.gif_longest;
                self.prefs.gif_fps = defaults.gif_fps;
                self.prefs.gif_colors = defaults.gif_colors;
                notifications::success(tr(Key::OutputSettingsReset));
            }
            Msg::Select(i) => self.select(i)?,
            Msg::Open => self.open()?,
            Msg::Save | Msg::SaveLeave => self.save(b, msg == Msg::SaveLeave, None)?,
            Msg::Discard => self.leave()?,
            Msg::Cycle(n) if self.modal == Modal::Emote => {
                let offset = self.offsets.get(List::Gear) as usize;
                let len = b
                    .selected()
                    .map_or(0, |c| c.wardrobe().equipment_catalog.emotes.len());
                self.offsets.set(
                    List::Gear,
                    offset
                        .saturating_add_signed(n * 8)
                        .min(len.saturating_sub(1) / 8 * 8),
                );
            }
            Msg::UseConfigured | Msg::Gear(_) => self.gear(b, msg)?,
            Msg::Dress => {
                self.screen = Screen::Wardrobe(Box::new(Style::new(
                    b.selected().ok_or(tr(Key::SelectACharacter))?,
                )?));
                self.offsets.set(List::Items, 0);
                self.offsets.set(List::Animals, 0);
                self.offsets.set(List::Categories, 0);
            }
            Msg::Room(_)
            | Msg::Group(_)
            | Msg::Category(_)
            | Msg::Species(_)
            | Msg::Item(_)
            | Msg::Clear
            | Msg::Cycle(_) => {
                if let Screen::Wardrobe(s) = &mut self.screen {
                    s.edit(b, msg, &mut self.offsets)?;
                }
            }
            Msg::Photo | Msg::Gif | Msg::Psd | Msg::Layers => self.output(b, msg)?,
            Msg::Adjust(Field::Tint(_)) => {
                self.edit_scene(b, msg, t)?;
                if let Some(c) = b.selected() {
                    let [h, s, _] = super::dialogs::tint::hsv(c.placement.color, self.tint_memory);
                    self.tint_memory = [h, s];
                }
            }
            _ => self.edit_scene(b, msg, t)?,
        }
        self.sync_emote_audio(b);
        if matches!(msg, Msg::Adjust(Field::Time))
            && let Some(character) = b.selected()
            && character.animation.action == crate::model::Action::Emote
            && !character.animation.paused
            && let Some(id) = character.wardrobe().equipment.emote.as_deref()
        {
            let cycle = emote_cycle(character);
            super::audio::restart_emote(id, cycle, self.prefs.emote_sound);
        }
        Ok(())
    }
    pub(super) fn sync_emote_audio(&self, b: &Booth) {
        let emote = b.selected().and_then(|character| {
            if character.animation.action == crate::model::Action::Emote
                && !character.animation.paused
            {
                character
                    .wardrobe()
                    .equipment
                    .emote
                    .as_deref()
                    .map(|id| (id, emote_cycle(character)))
            } else {
                None
            }
        });
        super::audio::set_emote(
            emote.map(|(id, _)| id),
            emote.map_or(0, |(_, cycle)| cycle),
            self.prefs.emote_sound,
        );
    }
    pub(super) fn apply_preferences(&self, b: &mut Booth) {
        let p = &self.prefs;
        crate::i18n::select(&p.language);
        if b.language != p.language && self.languages.contains(&p.language) {
            b.set_language(p.language.clone());
        }
        b.render_options = RenderOptions {
            shadows: p.show_shadows,
            pets: p.show_pets,
            gems: p.show_gems,
        };
    }
    fn back(&mut self) {
        if self.modal != Modal::Closed {
            self.modal = Modal::Closed;
            self.quitting = false;
            return;
        }
        match self.screen {
            Screen::Wardrobe(_) | Screen::Hidden => self.screen = Screen::Studio,
            Screen::Studio => self.modal = Modal::Project,
            Screen::Hub if !self.hub.query.is_empty() => self.hub.find(String::new()),
            Screen::Hub => self.exit = true,
        }
    }
    fn edit_scene(&mut self, b: &mut Booth, msg: Msg, t: f32) -> Result<(), String> {
        match msg {
            Msg::Hide => self.screen = Screen::Hidden,
            Msg::Mode(mode) => self.studio.mode = mode,
            Msg::Format(format) => self.studio.format = format,
            Msg::Scene(i) => b.switch_background(i),
            Msg::Section(section) => self.studio.section = section,
            Msg::Actor(i) if i < b.active_count() => b.selected = Some(i),
            Msg::Add => {
                b.add_or_restore()?;
                self.offsets
                    .set(List::Actors, b.active_count().saturating_sub(10) * 48);
            }
            Msg::Delete => {
                b.remove();
                self.modal = Modal::Closed;
            }
            Msg::Ratio => self.studio.ratio = (self.studio.ratio + 1) % RATIOS.len(),
            Msg::Watermark => {
                b.watermark = match b.watermark {
                    Watermark::Left => Watermark::Right,
                    Watermark::Right => Watermark::Hidden,
                    Watermark::Hidden => Watermark::Left,
                }
            }
            Msg::Transparent => {
                b.transparent = !b.transparent && b.backgrounds[b.background].transparency_option
            }
            _ => edit_actor(b, msg, t.clamp(0., 1.)),
        }
        if matches!(msg, Msg::Mode(_) | Msg::Section(_)) {
            // Keep the legacy Transform / Animation / Recorder indices stable.
            self.prefs.inspector_tab = match (self.studio.mode, self.studio.section) {
                (Mode::Background, _) => 3,
                (Mode::Capture, _) => 2,
                (_, Section::Transform) => 0,
                (_, Section::Motion) => 1,
                (_, Section::Pet) => 4,
            };
        }
        Ok(())
    }
    fn gear(&mut self, b: &mut Booth, msg: Msg) -> Result<(), String> {
        let c = b.selected_mut().ok_or(tr(Key::SelectACharacter))?;
        let w = c.wardrobe();
        let cat = &w.equipment_catalog;
        if self.modal == Modal::Emote {
            let id = if let Msg::Gear(i) = msg {
                cat.emotes.get(i).ok_or(tr(Key::Unavailable))?.id.clone()
            } else {
                cat.configured_emote(&w.equipment).to_owned()
            };
            c.use_emote(&id)?;
            super::audio::restart_emote(&id, 0, self.prefs.emote_sound);
        } else {
            let id = if let Msg::Gear(i) = msg {
                Some(
                    cat.booth_weapons(&w.equipment)
                        .get(i)
                        .ok_or(tr(Key::Unavailable))?
                        .id
                        .clone(),
                )
            } else {
                None
            };
            c.use_weapon(id.as_deref())?;
        }
        if self.modal != Modal::Equipment {
            self.modal = Modal::Closed;
        }
        Ok(())
    }
}
fn emote_cycle(character: &crate::character::Character) -> u64 {
    let Some(track) = character
        .animation
        .tracks
        .get(character.animation.control_track)
    else {
        return 0;
    };
    emote_cycle_index(track.time, character.duration(), track.looping)
}

fn emote_cycle_index(time: f32, duration: f32, looping: bool) -> u64 {
    if !looping || !duration.is_finite() || duration <= 0.0 || !time.is_finite() {
        return 0;
    }
    (time.max(0.0) / duration).floor() as u64
}
fn edit_actor(b: &mut Booth, msg: Msg, t: f32) {
    let Some(i) = b.selected else {
        return;
    };
    let Some(c) = b.characters.get_mut(i) else {
        return;
    };
    let p = &mut c.placement;
    let k = perspective(&b.backgrounds[b.background], p.position[1]);
    let idx = c.animation.control_track;
    match msg {
        Msg::Mirror => p.face_right = !p.face_right,
        Msg::PetMirror => p.pet_face_right = !p.pet_face_right,
        Msg::Reference => {
            let [x, y] = p.pet_position;
            let [a, b] = p.position;
            (p.pet_reference, p.pet_position) = if p.pet_reference == ReferenceFrame::World {
                (ReferenceFrame::Character, [(x - a) / k, (y - b) / k])
            } else {
                (ReferenceFrame::World, [a + x * k, b + y * k])
            };
        }
        Msg::Preset(a) => {
            c.set_action(a);
        }
        Msg::Pause => c.animation.paused = !c.animation.paused,
        Msg::Loop => {
            if let Some(track) = c.animation.tracks.get_mut(idx) {
                track.looping = !track.looping;
            }
        }
        Msg::Adjust(field) => match field {
            Field::X => p.position[0] = 17.76 * t - 8.88,
            Field::Depth => {
                let y = 9.5 * t - 5.;
                p.height += y - p.position[1];
                p.position[1] = y;
            }
            Field::Height => p.height = 13. * t - 5.,
            Field::Size => p.scale = 0.05 + 2.95 * t,
            Field::Angle => p.rotation = 360. * t - 180.,
            Field::Target => p.target_angle = 360. * t - 180.,
            Field::Shadow => p.shadow_alpha = t,
            Field::Level => c.level = (999. * t).round() as u32,
            Field::PetX => p.pet_position[0] = 24. * t - 12.,
            Field::PetY => p.pet_position[1] = 16. * t - 8.,
            Field::Tint(i) => {
                if let Some(v) = p.color.get_mut(i) {
                    *v = t;
                }
            }
            Field::Time => {
                c.seek(c.duration() * t);
            }
            Field::Speed => {
                if let Some(track) = c.animation.tracks.get_mut(idx) {
                    track.speed = t * 4.;
                }
            }
        },
        _ => {}
    }
}

#[cfg(test)]
mod emote_audio_tests {
    use super::emote_cycle_index;

    #[test]
    fn audio_cycle_advances_at_animation_loop_boundaries() {
        assert_eq!(emote_cycle_index(0.99, 1.0, true), 0);
        assert_eq!(emote_cycle_index(1.0, 1.0, true), 1);
        assert_eq!(emote_cycle_index(2.25, 1.0, true), 2);
    }

    #[test]
    fn invalid_or_non_looping_timing_has_no_audio_cycle() {
        assert_eq!(emote_cycle_index(4.0, 1.0, false), 0);
        assert_eq!(emote_cycle_index(4.0, 0.0, true), 0);
        assert_eq!(emote_cycle_index(f32::NAN, 1.0, true), 0);
    }
}

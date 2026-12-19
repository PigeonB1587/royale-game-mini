use super::{
    audio,
    design::*,
    dialogs,
    frame::*,
    hub::{Hub, Library},
    input::NativeInput,
    interaction::Router,
    jobs::{Done, Job},
    layout,
    message::*,
    notifications, settings,
    studio::{Drag, Studio},
    style::Style,
};
use crate::{booth::Booth, preferences::Preferences, startup::Loading};
use macroquad::prelude::*;
use std::{sync::Arc, time::Instant};
mod autosave;
mod feedback;
mod presentation;
mod verify;
pub(crate) use verify::{studio_shot, verify, verify_projects};

pub(super) enum Screen {
    Hub,
    Studio,
    Hidden,
    Wardrobe(Box<Style>),
}
pub(super) struct App {
    pub screen: Screen,
    pub modal: Modal,
    pub prefs: Preferences,
    pub languages: Arc<Vec<String>>,
    initial_vsync: bool,
    pub hub: Hub,
    pub tint_memory: [f32; 2],
    pub studio: Studio,
    pub offsets: Offsets,
    pub input: NativeInput,
    pub pending: Option<Prompt>,
    pub job: Job<Done>,
    pub staged: Option<Booth>,
    pub last_click: Option<(usize, Instant)>,
    pub quitting: bool,
    pub exit: bool,
    pub prepare: bool,
    pub invalidate: bool,
    autosave: autosave::Autosave,
    router: Router,
    curtain: Option<f32>,
    motion: feedback::Motion,
    close_requested: bool,
}
impl App {
    fn new(b: &Booth, mut prefs: Preferences) -> Self {
        if !b.characters[0]
            .wardrobe()
            .available_languages
            .contains(&prefs.language)
        {
            prefs.language = "english".into();
        }
        Self {
            screen: Screen::Hub,
            modal: Modal::Closed,
            initial_vsync: prefs.vsync,
            autosave: autosave::Autosave::new(prefs.clone()),
            prefs,
            languages: b.characters[0].wardrobe().available_languages.clone(),
            hub: Hub::default(),
            tint_memory: [0.; 2],
            studio: Studio::default(),
            offsets: Offsets::default(),
            input: NativeInput::default(),
            pending: None,
            job: Job::default(),
            staged: None,
            last_click: None,
            quitting: false,
            exit: false,
            prepare: false,
            invalidate: false,
            router: Router::default(),
            curtain: None,
            motion: feedback::Motion::default(),
            close_requested: false,
        }
    }
    fn frame(&self, b: &Booth, size: Vec2, status: Option<String>) -> Frame {
        let mut f = Frame::new(size);
        if let Modal::Settings(page) = self.modal {
            settings::view(
                &mut f,
                page,
                &self.prefs,
                &self.languages,
                self.initial_vsync,
                &self.studio,
                &self.offsets,
            );
        } else {
            match &self.screen {
                Screen::Hub => self.hub.view(&mut f, &self.offsets),
                Screen::Wardrobe(s) => s.view(&mut f, &self.offsets),
                Screen::Studio => self.studio.view(&mut f, b, &self.offsets),
                Screen::Hidden => {}
            }
            if self.modal == Modal::Outfit
                && let Screen::Wardrobe(style) = &self.screen
            {
                style.summary(&mut f);
            } else {
                dialogs::view(
                    &mut f,
                    b,
                    self.modal,
                    &self.offsets,
                    self.quitting,
                    self.tint_memory,
                );
            }
        }
        if let Some(text) = status {
            let r = f.dialog(368., 122.);
            f.title(r, text);
        }
        if self.studio.recorder.busy() {
            f.hits.retain(|h| h.msg == Msg::Gif);
            f.scroll.clear();
        }
        f
    }
    fn tick(&mut self, b: &mut Booth) -> Result<(), String> {
        let dt = get_frame_time().min(0.1);
        self.studio.encoder.poll(
            self.modal == Modal::Settings(Page::Output)
                || (self.studio.mode == Mode::Capture && self.studio.format == Format::Gif),
        );
        if let Some(result) = self.job.poll() {
            match result {
                Ok(done) => self.complete(b, done)?,
                Err(e) => {
                    self.staged = None;
                    if matches!(self.hub.library, Library::Loading) {
                        self.hub.library = Library::Error;
                    }
                    return Err(e.into());
                }
            }
        }
        let value = self.input.poll();
        if !self.input.active()
            && let Some(p) = self.pending.take()
            && let Some(text) = value
        {
            self.submit(b, p, text)?;
        }
        if let Some(result) = self.studio.recorder.tick() {
            self.complete(b, Done::Output(result?))?;
        }
        match &mut self.screen {
            Screen::Studio | Screen::Hidden => b.update(dt),
            Screen::Wardrobe(s) => {
                s.set_language(&b.language);
                if let Err(e) = s.tick(dt) {
                    self.screen = Screen::Studio;
                    return Err(e);
                }
            }
            Screen::Hub => {}
        }
        for fold in &mut self.studio.folds {
            fold.tick(dt);
        }
        Ok(())
    }
    // Submit a fully black frame before creating Spine objects on the render thread.
    // Keep pumping the asynchronous texture worker behind the curtain.
    fn transition(&mut self, b: &mut Booth) -> Result<(), String> {
        let Some(t) = self.curtain else {
            return Ok(());
        };
        let dt = get_frame_time().min(0.04);
        if t < 1. {
            self.curtain = Some((t + dt / 0.22).min(1.));
        } else if t == 1. {
            self.curtain = Some(1.01);
            self.update(b, Msg::Dress, 0.)?;
        } else if !matches!(&self.screen,Screen::Wardrobe(s) if !s.ready()) {
            let next = t + dt / 0.32;
            self.curtain = (next < 2.).then_some(next);
        }
        Ok(())
    }
    fn interrupt(&mut self) {
        self.close_requested |= is_quit_requested();
        if self.close_requested || is_key_pressed(KeyCode::Escape) {
            self.input.cancel();
            self.pending = None;
            if self.job.cancel_read() && matches!(self.hub.library, Library::Loading) {
                self.hub.library = Library::Cancelled;
            }
        }
    }
    fn handle(&mut self, b: &mut Booth, f: &Frame) -> Result<(), String> {
        if self.input.active() || self.job.busy() {
            return Ok(());
        }
        if std::mem::take(&mut self.close_requested) {
            if matches!(self.screen, Screen::Hub) {
                self.exit = true;
            } else {
                if self.studio.recorder.busy() {
                    self.studio.recorder.cancel();
                }
                self.quitting = true;
                self.modal = Modal::Leave;
            }
            return Ok(());
        }
        if self.motion.closing() {
            return Ok(());
        }
        let event = self
            .shortcut()
            .map(|m| (m, 0.))
            .or_else(|| self.router.route(f, &mut self.offsets));
        if let Some((msg, t)) = event {
            self.studio.drag = Drag::Idle;
            if !matches!(msg, Msg::Adjust(_) | Msg::PickTint(..)) {
                audio::click();
            }
            if let Msg::TogglePanel(right) = msg {
                self.studio.folds[usize::from(right)].toggle();
            } else if msg == Msg::Dress {
                self.curtain = Some(0.);
            } else if let Msg::LabPage(next) = msg {
                if let Some(list) = f.scroll.iter().find(|s| s.horizontal()) {
                    self.offsets.shift(
                        *list,
                        (list.page() - 32.) * if next { 1. } else { -1. },
                        false,
                    );
                }
            } else {
                self.update(b, msg, t)?;
            }
        } else if !f.modal
            && matches!(self.screen, Screen::Studio)
            && self.studio.mode == Mode::Actors
        {
            self.drag(b, f);
        }
        Ok(())
    }
    fn shortcut(&self) -> Option<Msg> {
        if self.modal != Modal::Closed {
            return None;
        }
        if matches!(self.screen, Screen::Studio | Screen::Hidden) && is_key_pressed(KeyCode::F12) {
            return Some(Msg::Photo);
        }
        match self.screen {
            Screen::Hidden if is_mouse_button_pressed(MouseButton::Left) => Some(Msg::Back),
            Screen::Studio if is_key_down(KeyCode::LeftControl) && is_key_pressed(KeyCode::S) => {
                Some(Msg::Save)
            }
            Screen::Wardrobe(ref s) if s.in_detail() => None,
            Screen::Wardrobe(_) => [
                (KeyCode::Q, Msg::Cycle(-1)),
                (KeyCode::E, Msg::Cycle(1)),
                (KeyCode::Backspace, Msg::Clear),
                (KeyCode::C, Msg::Cycle(0)),
            ]
            .into_iter()
            .find_map(|(key, msg)| is_key_pressed(key).then_some(msg)),
            _ => None,
        }
    }
    fn drag(&mut self, b: &mut Booth, f: &Frame) {
        let pos = layout::mouse();
        let canvas = Studio::live_canvas(f.size);
        if !is_mouse_button_down(MouseButton::Left) {
            self.studio.drag = Drag::Idle;
            return;
        }
        if is_mouse_button_pressed(MouseButton::Left)
            && canvas.contains(pos)
            && !f.panels.iter().any(|r| r.contains(pos))
            && !f.hits.iter().any(|h| h.rect.contains(pos))
        {
            self.studio.drag = Drag::begin(b, canvas, pos);
        }
        self.studio.drag.apply(b, canvas, pos);
    }
}
pub(crate) async fn run(mut booth: Booth, fonts: [&Font; 4], mut ui: Loading, prefs: Preferences) {
    prevent_quit();
    let mut app = App::new(&booth, prefs);
    app.apply_preferences(&mut booth);
    if let Err(e) = app.refresh() {
        app.hub.library = Library::Error;
        notifications::error(e);
    }
    let mut last_error = None;
    loop {
        let was_blocked = app.input.active() || app.job.busy();
        app.interrupt();
        if let Err(e) = app.tick(&mut booth) {
            notifications::error(e);
        }
        app.sync_emote_audio(&booth);
        if let Err(e) = app.transition(&mut booth) {
            notifications::error(e);
        }
        if app.prepare {
            app.close_requested |= ui.prepare_scene(&mut booth).await;
            app.prepare = false;
        }
        app.autosave.tick(&app.prefs, app.exit);
        if app.exit && !app.autosave.busy() && !app.job.busy() {
            break;
        }
        app.offsets.tick(get_frame_time());
        let mut f = app.frame(&booth, layout::size(), app.job.status());
        app.motion
            .navigate(&mut f, &app.studio, &app.screen, get_frame_time());
        app.motion.update(&mut f, get_frame_time());
        feedback::pointer(&mut f, &app.screen, layout::mouse(), app.router.focus());
        notifications::append(&mut f);
        match app.render(&mut booth, &mut ui, &f, fonts) {
            Ok(()) => last_error = None,
            Err(e) => {
                if last_error.as_ref() != Some(&e) {
                    notifications::error(e.clone());
                    last_error = Some(e);
                }
                ui.renderer.draw(&f, fonts, None);
            }
        }
        if let Some(t) = app.curtain {
            set_default_camera();
            let x = t.min((2. - t) / 0.99);
            let alpha = x * x * (3. - 2. * x);
            draw_rectangle(
                0.,
                0.,
                screen_width(),
                screen_height(),
                Color { a: alpha, ..BLACK },
            );
        }
        if !app.exit
            && app.curtain.is_none()
            && (!was_blocked || app.close_requested)
            && let Err(e) = app.handle(&mut booth, &f)
        {
            notifications::error(e);
        }
        next_frame().await;
    }
}

//! UI feedback and emote sounds, kept on the Macroquad thread.
use macroquad::audio::{
    PlaySoundParams, Sound, load_sound, play_sound, play_sound_once, stop_sound,
};
use std::{cell::RefCell, collections::HashMap};

thread_local! {
    static CLICK: RefCell<Option<Sound>> = const { RefCell::new(None) };
    static EMOTES: RefCell<HashMap<String, Sound>> = RefCell::new(HashMap::new());
    static CURRENT_EMOTE: RefCell<Option<(String, u64)>> = const { RefCell::new(None) };
}

pub async fn init() {
    match load_sound(crate::assets::BUTTON_SOUND).await {
        Ok(sound) => CLICK.with(|slot| *slot.borrow_mut() = Some(sound)),
        Err(error) => tracing::warn!("Failed to load UI click sound: {error}"),
    }
    let emotes: Vec<crate::equipment::Emote> = match crate::assets::read_config("emotes") {
        Ok(emotes) => emotes,
        Err(error) => {
            tracing::warn!("Failed to load emote sound catalog: {error}");
            return;
        }
    };
    for emote in emotes {
        let Some(path) = emote.sound else { continue };
        let path = crate::assets::path(path);
        match load_sound(path.to_string_lossy().as_ref()).await {
            Ok(sound) => EMOTES.with(|sounds| {
                sounds.borrow_mut().insert(emote.id, sound);
            }),
            Err(error) => tracing::warn!("Failed to load emote sound {}: {error}", path.display()),
        }
    }
}

pub fn click() {
    CLICK.with(|slot| {
        if let Some(sound) = slot.borrow().as_ref() {
            play_sound_once(sound);
        }
    });
}

pub fn set_emote(id: Option<&str>, cycle: u64, enabled: bool) {
    let Some(id) = id.filter(|_| enabled) else {
        stop_emote();
        return;
    };
    let already_current = CURRENT_EMOTE.with(|current| {
        current
            .borrow()
            .as_ref()
            .is_some_and(|(current_id, current_cycle)| current_id == id && *current_cycle == cycle)
    });
    if already_current {
        return;
    }
    stop_emote();
    EMOTES.with(|sounds| {
        if let Some(sound) = sounds.borrow().get(id) {
            play_sound(
                sound,
                PlaySoundParams {
                    looped: true,
                    volume: 1.0,
                },
            );
            CURRENT_EMOTE.with(|current| {
                *current.borrow_mut() = Some((id.to_owned(), cycle));
            });
        }
    });
}

pub fn restart_emote(id: &str, cycle: u64, enabled: bool) {
    stop_emote();
    set_emote(Some(id), cycle, enabled);
}

pub fn stop_emote() {
    CURRENT_EMOTE.with(|current| {
        if let Some((id, _)) = current.borrow_mut().take() {
            EMOTES.with(|sounds| {
                if let Some(sound) = sounds.borrow().get(&id) {
                    stop_sound(sound);
                }
            });
        }
    });
}

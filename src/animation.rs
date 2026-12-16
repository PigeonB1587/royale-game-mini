//! Multi-track action resolution and deterministic restore/seek.
use crate::{
    equipment::{Catalog, Emote, Weapon},
    model::{AnimationData, EquipmentData, MAX_TRACKS},
};
use rusty_spine::{Physics, controller::SkeletonController};

const COSMETICS_ANIMATION: &str = "misc/cosmetics";
// Keep the automatic layer above all user tracks without consuming one of them.
const COSMETICS_TRACK: usize = MAX_TRACKS;

#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedTrack {
    pub clip: Option<String>,
    pub initial: Option<String>,
    pub alternate: Option<String>,
    pub interval: f32,
}

fn resolve(token: &str, weapon: Option<&Weapon>, emote: Option<&Emote>) -> ResolvedTrack {
    let clip = match token {
        "aim/*" => weapon.and_then(|w| w.spine_aim_anim_key.clone()),
        "attacks/*" => weapon.and_then(|w| w.spine_atk_anim_key.clone()),
        "reload/*" => weapon.and_then(|w| w.reload_spine_anim_key.clone()),
        "emotes/*" => emote.map(|e| e.emote_spine_key.clone()),
        "misc/backpack_open" => Some("misc/backpack_loop".into()),
        "misc/open_crate" => Some("misc/open_crate_loop".into()),
        "" => None,
        _ => Some(token.into()),
    };
    let initial = match token {
        "misc/backpack_open" | "misc/open_crate" => Some(token.into()),
        "emotes/*" => emote.and_then(|e| e.emote_spine_key_initial.clone()),
        _ => None,
    };
    let alternate = if clip
        .as_deref()
        .is_some_and(|s| s.starts_with("attacks/fire"))
    {
        weapon.and_then(|w| w.spine_atk_alternate_anim_key.clone())
    } else {
        None
    };
    let interval = if alternate.is_some() {
        weapon.map_or(0.0, |w| w.shot_interval)
    } else {
        0.0
    };
    ResolvedTrack {
        clip,
        initial,
        alternate,
        interval,
    }
}

#[derive(Default)]
pub struct AnimationRuntime {
    resolved: Vec<ResolvedTrack>,
}
impl AnimationRuntime {
    pub fn resolve(
        data: &AnimationData,
        catalog: &Catalog,
        equipment: &EquipmentData,
    ) -> Vec<ResolvedTrack> {
        let emote = catalog.emote(equipment);
        data.tracks
            .iter()
            .enumerate()
            .take(MAX_TRACKS)
            .map(|(i, t)| {
                if t.token == "run/run_emotes"
                    && data
                        .tracks
                        .get(i + 1)
                        .is_some_and(|next| next.token.starts_with("emotes/"))
                    && let Some(walk) = emote.and_then(|e| e.emote_spine_key_walk.as_deref())
                {
                    return resolve(walk, catalog.weapon(equipment), emote);
                }
                resolve(&t.token, catalog.weapon(equipment), emote)
            })
            .collect()
    }
    pub fn configure(
        &mut self,
        controller: &mut SkeletonController,
        data: &AnimationData,
        catalog: &Catalog,
        equipment: &EquipmentData,
        force: bool,
    ) -> Result<(), String> {
        let resolved = Self::resolve(data, catalog, equipment);
        if !force && self.resolved == resolved {
            return Ok(());
        }
        // Validate every explicit clip before clearing any existing track.
        for (r, track) in resolved.iter().zip(&data.tracks) {
            for clip in [&r.clip, &r.initial, &r.alternate].into_iter().flatten() {
                if controller.skeleton.data().find_animation(clip).is_none() {
                    return Err(format!("Unknown animation {clip}"));
                }
            }
            if force
                && track.current_clip.as_ref().is_some_and(|clip| {
                    [&r.clip, &r.initial, &r.alternate]
                        .into_iter()
                        .all(|resolved| resolved.as_ref() != Some(clip))
                })
            {
                return Err(format!("Saved clip does not match track {}", track.token));
            }
        }
        if force {
            controller.animation_state.clear_tracks();
        } else {
            for i in resolved.len()..self.resolved.len() {
                controller.animation_state.clear_track(i);
            }
        }
        controller.skeleton.set_to_setup_pose();
        for (i, (r, t)) in resolved.iter().zip(&data.tracks).enumerate() {
            if !force && self.resolved.get(i) == Some(r) {
                continue;
            }
            controller.animation_state.clear_track(i);
            let Some(clip) = &r.clip else { continue };
            let restored = t.current_clip.as_ref().filter(|name| {
                force
                    && (Some(*name) == r.clip.as_ref()
                        || Some(*name) == r.initial.as_ref()
                        || Some(*name) == r.alternate.as_ref())
            });
            let first = restored.or(r.initial.as_ref()).unwrap_or(clip);
            let initial = r.initial.as_ref() == Some(first);
            let alternate = r.alternate.is_some();
            {
                let mut entry = controller
                    .animation_state
                    .set_animation_by_name(i, first, t.looping && !initial && !alternate)
                    .map_err(|e| format!("{e:?}"))?;
                entry.set_track_time(if force { t.time } else { 0.0 });
                entry.set_timescale(t.speed);
                entry.set_mix_duration(0.0);
            }
        }
        self.resolved = resolved;
        self.apply(controller);
        Ok(())
    }
    pub fn configure_cosmetics(
        &self,
        controller: &mut SkeletonController,
        data: &mut AnimationData,
        enabled: bool,
    ) -> Result<(), String> {
        if !enabled {
            if controller
                .animation_state
                .get_current(COSMETICS_TRACK)
                .is_some()
            {
                controller.animation_state.clear_track(COSMETICS_TRACK);
                self.apply(controller);
            }
            data.cosmetics_time = None;
            return Ok(());
        }
        if controller
            .skeleton
            .data()
            .find_animation(COSMETICS_ANIMATION)
            .is_none()
        {
            return Err(format!("Unknown animation {COSMETICS_ANIMATION}"));
        }
        if controller
            .animation_state
            .get_current(COSMETICS_TRACK)
            .is_none()
        {
            let mut entry = controller
                .animation_state
                .set_animation_by_name(COSMETICS_TRACK, COSMETICS_ANIMATION, true)
                .map_err(|e| format!("{e:?}"))?;
            entry.set_mix_duration(0.0);
            entry.set_track_time(data.cosmetics_time.unwrap_or(0.0));
        }
        data.cosmetics_time = controller
            .animation_state
            .get_current(COSMETICS_TRACK)
            .map(|entry| entry.track_time());
        self.apply(controller);
        Ok(())
    }
    pub fn update(
        &mut self,
        controller: &mut SkeletonController,
        data: &mut AnimationData,
        dt: f32,
    ) {
        let delta = if data.paused { 0.0 } else { dt };
        for (i, t) in data.tracks.iter().enumerate() {
            if let Some(mut entry) = controller.animation_state.track_at_index_mut(i) {
                entry.set_timescale(t.speed);
                if self.resolved.get(i).is_some_and(|r| {
                    r.alternate.is_none() && r.initial.as_deref() != Some(entry.animation().name())
                }) {
                    entry.set_looping(t.looping);
                }
            }
        }
        controller.animation_state.update(delta);
        for (i, r) in self.resolved.iter().enumerate() {
            let Some(clip) = &r.clip else { continue };
            // Resolve initial→loop ourselves so a large frame, pause or seek
            // cannot advance a queued entry using Spine's previous-frame clock.
            if delta > 0.0 && data.tracks[i].speed > 0.0 {
                let remaining = controller.animation_state.get_current(i).and_then(|entry| {
                    let animation = entry.animation();
                    (r.initial.as_deref() == Some(animation.name())
                        && entry.track_time() >= animation.duration())
                    .then_some(entry.track_time() - animation.duration())
                });
                if let Some(time) = remaining {
                    let mut entry = controller
                        .animation_state
                        .set_animation_by_name(i, clip, data.tracks[i].looping)
                        .expect("validated animation");
                    entry.set_mix_duration(0.0);
                    entry.set_timescale(data.tracks[i].speed);
                    entry.set_track_time(time);
                }
            }
            let Some(alternate) = &r.alternate else {
                continue;
            };
            if delta > 0.0 && data.tracks[i].looping && data.tracks[i].speed > 0.0 {
                let switch = controller.animation_state.get_current(i).and_then(|entry| {
                    let animation = entry.animation();
                    let first = animation.name();
                    let mut time = entry.track_time();
                    let period = animation.duration() + r.interval;
                    if time < period {
                        return None;
                    }
                    let other = if first == clip { alternate } else { clip };
                    let other_period =
                        controller.skeleton.data().find_animation(other)?.duration() + r.interval;
                    let cycle = period + other_period;
                    if cycle <= 0.0 {
                        return None;
                    }
                    time %= cycle;
                    if time >= period {
                        Some((other.clone(), time - period))
                    } else {
                        Some((first.to_owned(), time))
                    }
                });
                if let Some((next, time)) = switch
                    && let Ok(mut entry) = controller
                        .animation_state
                        .set_animation_by_name(i, &next, false)
                {
                    entry.set_mix_duration(0.0);
                    entry.set_timescale(data.tracks[i].speed);
                    entry.set_track_time(time);
                }
            }
        }
        controller.animation_state.apply(&mut controller.skeleton);
        controller.skeleton.update(delta);
        for (i, t) in data.tracks.iter_mut().enumerate() {
            if let Some(entry) = controller.animation_state.get_current(i) {
                t.time = entry.track_time();
                t.current_clip = Some(entry.animation().name().into());
            } else {
                t.time = 0.0;
                t.current_clip = None;
            }
        }
        data.cosmetics_time = controller
            .animation_state
            .get_current(COSMETICS_TRACK)
            .map(|entry| entry.track_time());
    }
    pub fn seek(&self, controller: &mut SkeletonController, data: &mut AnimationData, time: f32) {
        let i = data.control_track;
        if let Some(mut entry) = controller.animation_state.track_at_index_mut(i) {
            entry.set_track_time(time.max(0.0));
            entry.set_animation_last(time.max(0.0));
            if let Some(t) = data.tracks.get_mut(i) {
                t.time = time.max(0.0);
            }
        }
        if let Some(mut entry) = controller
            .animation_state
            .track_at_index_mut(COSMETICS_TRACK)
        {
            entry.set_track_time(time.max(0.0));
            entry.set_animation_last(time.max(0.0));
            data.cosmetics_time = Some(time.max(0.0));
        }
        self.apply(controller);
    }
    fn apply(&self, controller: &mut SkeletonController) {
        controller.skeleton.set_bones_to_setup_pose();
        controller.animation_state.apply(&mut controller.skeleton);
        controller.skeleton.update_world_transform(Physics::Reset);
    }
    pub fn duration(&self, controller: &SkeletonController, track: usize) -> f32 {
        controller
            .animation_state
            .get_current(track)
            .map_or(0.0, |t| t.animation().duration())
    }
}

#[cfg(test)]
mod tests;

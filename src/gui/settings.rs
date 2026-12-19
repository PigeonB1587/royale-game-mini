//! Display and output preferences shared by the studio and exporters.
use super::{design::*, frame::*, message::*};
use crate::i18n::{Key, tr};
use crate::preferences::Preferences;
use macroquad::prelude::*;

use crate::i18n::LANGUAGES;
pub(super) const OUTPUT: [Setting; 4] =
    [Setting::Photo, Setting::Gif, Setting::Fps, Setting::Colors];
pub(super) const VISIBLE: [Setting; 3] = [Setting::Shadows, Setting::Pets, Setting::Gems];
pub(super) const DISPLAY: [Setting; 2] = [Setting::Vsync, Setting::LowPerformance];
pub(super) const GENERAL: [Setting; 1] = [Setting::EmoteSound];
pub(super) fn switch(on: bool) -> &'static str {
    if on { tr(Key::On) } else { tr(Key::Off) }
}
fn next(value: &mut u32, values: &[u32]) {
    *value = values
        .iter()
        .position(|v| v == value)
        .map_or(values[0], |i| values[(i + 1) % values.len()]);
}
pub(super) fn change(p: &mut Preferences, key: Setting, languages: &[String]) {
    match key {
        Setting::Language(i) => {
            if let Some(v) = languages.get(i) {
                p.language.clone_from(v)
            }
        }
        Setting::Vsync => p.vsync = !p.vsync,
        Setting::Shadows => p.show_shadows = !p.show_shadows,
        Setting::Pets => p.show_pets = !p.show_pets,
        Setting::Gems => p.show_gems = !p.show_gems,
        Setting::LowPerformance => p.low_performance = !p.low_performance,
        Setting::EmoteSound => p.emote_sound = !p.emote_sound,
        Setting::Photo => next(&mut p.photo_longest, &[1280, 1920, 2560]),
        Setting::Gif => next(&mut p.gif_longest, &[480, 720, 1080]),
        Setting::Fps => next(&mut p.gif_fps, &[10, 20, 25, 50]),
        Setting::Colors => next(&mut p.gif_colors, &[64, 128, 256]),
    }
}

pub(super) fn view(
    f: &mut Frame,
    page: Page,
    p: &Preferences,
    languages: &[String],
    initial_vsync: bool,
    studio: &super::studio::Studio,
    offsets: &Offsets,
) {
    f.begin_modal();
    let x = (f.size.x * 0.05).max(f.size.x * 0.5 - 650.);
    let nav = Rect::new(x, 106., 268., 232.);
    let body = Rect::new(nav.right() + 22., nav.y, 610., f.size.y - 216.);
    f.left(
        Rect::new(x, 30., 360., 52.),
        tr(Key::SettingsLabel),
        HERO,
        WHITE,
    );
    f.panel(nav, Shape::Settings);
    f.panel(body, Shape::Settings);
    for (i, (tab, name, icon)) in [
        (
            Page::General,
            tr(Key::General),
            "assets/ui/lobby/NewMenuSideMenuGear.png",
        ),
        (
            Page::Display,
            tr(Key::Display),
            "assets/ui/studio/PanelDisplay.png",
        ),
        (
            Page::Studio,
            tr(Key::PhotoBooth),
            "assets/icons/ui/customizeicons/icon_animal.png",
        ),
        (
            Page::Output,
            tr(Key::Output),
            "assets/ui/studio/PanelOutput.png",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let r = Rect::new(x + 20., nav.y + 17. + 52. * i as f32, 228., 42.);
        let (fill, ink) = if tab == page {
            (SELECTION, ON_SELECTION)
        } else {
            (f.palette.control, f.palette.text)
        };
        f.shape(r, Shape::Button, fill);
        f.art(Rect::new(r.x + 17., r.y + 12., 18., 18.), icon, ink, 0.);
        f.left(Rect::new(r.x + 44., r.y, 170., r.h), name, BODY, ink);
        f.hit(r, Msg::Dialog(Modal::Settings(tab)));
    }
    let keys: &[Setting] = match page {
        Page::General => &GENERAL,
        Page::Display => &DISPLAY,
        Page::Studio => &VISIBLE,
        Page::Output => &OUTPUT,
    };
    let area = Rect::new(body.x + 24., body.y + 24., body.w - 48., body.h - 82.);
    let count = if page == Page::General {
        languages.len() + GENERAL.len()
    } else if page == Page::Output {
        keys.len() + 4
    } else {
        keys.len()
    };
    const PITCH: f32 = 52.;
    let w = f.list(List::Settings, area, count, PITCH, 1, offsets);
    let visible = w.first..count.min(w.first + w.count);
    for (row, i) in visible.enumerate() {
        let r = Rect::new(area.x, area.y + row as f32 * PITCH - w.shift, area.w, 43.);
        if page == Page::General {
            if i >= languages.len() {
                let Some(&key) = GENERAL.get(i - languages.len()) else {
                    continue;
                };
                option(f, r, p, key);
                continue;
            }
            let key = &languages[i];
            let name = LANGUAGES
                .iter()
                .find(|v| v.0 == key)
                .map_or(key.as_str(), |v| v.1);
            let active = key == &p.language;
            let ink = if active { ON_SELECTION } else { f.palette.text };
            f.shape(r, Shape::Button, if active { SELECTION } else { ROW_COLOR });
            f.left(label_area(r), name, BODY, ink);
            if active {
                f.label(
                    Rect::new(r.right() - 100., r.y, 94., r.h),
                    tr(Key::Active),
                    SMALL,
                    ink,
                );
            }
            f.hit(r, Msg::Set(Setting::Language(i)));
        } else {
            if let Some(&key) = keys.get(i) {
                option(f, r, p, key);
            } else {
                output_info(f, r, p, studio, i - keys.len());
            }
        }
    }
    f.end_list(w);
    let hint = match page {
        Page::General => tr(Key::LanguageHint),
        Page::Display if initial_vsync != p.vsync => tr(Key::VsyncChangedRestartToApply),
        Page::Display => tr(Key::DisplayHint),
        Page::Studio => tr(Key::StudioHint),
        Page::Output => tr(Key::OutputHint),
    };
    f.left(
        Rect::new(area.x + 16., body.bottom() - 49., area.w - 32., ROW),
        hint,
        SMALL,
        f.palette.muted,
    );
    f.button(
        Rect::new(f.size.x - x - 126., f.size.y - 74., 126., 44.),
        tr(Key::EscBack),
        Msg::Back,
        Tone::Plain,
    );
}
fn output_info(
    f: &mut Frame,
    r: Rect,
    p: &Preferences,
    studio: &super::studio::Studio,
    index: usize,
) {
    use super::studio::Encoder;
    f.shape(r, Shape::Button, ROW_COLOR);
    let action = Rect::new(r.right() - 141., r.y + 3., 138., r.h - 6.);
    match index {
        0 => {
            let text = match &studio.encoder {
                Encoder::Ready(version) => format!("FFmpeg  {version}"),
                state => state.blocker().unwrap_or_default().to_owned(),
            };
            f.left(
                Rect::new(r.x + 18., r.y, r.w - 170., r.h),
                text,
                BODY,
                if matches!(studio.encoder, Encoder::Failed(_)) {
                    color_u8!(255, 181, 117, 255)
                } else {
                    WHITE
                },
            );
            f.button(
                action,
                tr(Key::CheckAgain),
                Msg::ProbeEncoder,
                if studio.encoder.checking() {
                    Tone::Disabled
                } else {
                    Tone::Plain
                },
            );
        }
        1 | 2 => {
            let (label, long) = if index == 1 {
                (tr(Key::PhotoPsd), p.photo_longest)
            } else {
                ("GIF", p.gif_longest)
            };
            let (width, height) = studio.dimensions(long);
            f.left(
                label_area(r),
                format!(
                    "{label} {}  ·  {}",
                    tr(Key::SizeLabel),
                    crate::project::RATIOS[studio.ratio]
                ),
                BODY,
                WHITE,
            );
            f.label(
                Rect::new(r.right() - 224., r.y, 221., r.h),
                format!("{width} × {height} px"),
                BODY,
                f.palette.muted,
            );
        }
        _ => {
            f.left(
                label_area(r),
                tr(Key::ResetSizeFrameRateAndColors),
                BODY,
                WHITE,
            );
            f.button(action, tr(Key::Reset), Msg::ResetOutput, Tone::Plain);
        }
    }
}
fn label_area(r: Rect) -> Rect {
    Rect::new(r.x + 18., r.y, r.w - 254., r.h)
}
const ROW_COLOR: Color = color_u8!(55, 58, 60, 255);
fn option(f: &mut Frame, r: Rect, p: &Preferences, key: Setting) {
    let (label, toggle) = match key {
        Setting::Vsync => (tr(Key::VSync), Some(p.vsync)),
        Setting::Shadows => (tr(Key::CharacterShadows), Some(p.show_shadows)),
        Setting::Pets => (tr(Key::ShowPet), Some(p.show_pets)),
        Setting::Gems => (tr(Key::LevelGems), Some(p.show_gems)),
        Setting::LowPerformance => (tr(Key::LowPerformance), Some(p.low_performance)),
        Setting::EmoteSound => (tr(Key::EmoteSound), Some(p.emote_sound)),
        Setting::Photo => (tr(Key::PhotoPsdLongSide), None),
        Setting::Gif => (tr(Key::GifLongSide), None),
        Setting::Fps => (tr(Key::GifFrameRate), None),
        Setting::Colors => (tr(Key::GifPalette), None),
        Setting::Language(_) => return,
    };
    f.shape(r, Shape::Button, ROW_COLOR);
    f.left(label_area(r), label, BODY, f.palette.text);
    let track = Rect::new(r.right() - 224., r.y + 3., 221., r.h - 6.);
    f.shape(track, Shape::Button, f.palette.control);
    if let Some(on) = toggle {
        for right in [false, true] {
            let b = Rect::new(
                track.x + 3. + if right { 108. } else { 0. },
                track.y + 3.,
                107.,
                track.h - 6.,
            );
            let name = switch(right);
            if right == on {
                f.shape(b, Shape::Button, SELECTION);
            } else {
                f.hit(b, Msg::Set(key));
            }
            f.label(
                b,
                name,
                BODY,
                if right == on {
                    ON_SELECTION
                } else {
                    f.palette.muted
                },
            );
        }
    } else {
        let value = match key {
            Setting::Photo => format!("{} px", p.photo_longest),
            Setting::Gif => format!("{} px", p.gif_longest),
            Setting::Fps => format!("{} fps", p.gif_fps),
            Setting::Colors => format!("{} {}", p.gif_colors, tr(Key::Colors)),
            _ => return,
        };
        f.label(track, value, BODY, f.palette.text);
        f.label(
            Rect::new(track.right() - 42., track.y, 36., track.h),
            ">",
            BODY,
            f.palette.muted,
        );
        f.hit(track, Msg::Set(key));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unsupported_language_and_output_wrap() {
        let mut p = Preferences {
            gif_fps: 50,
            ..Default::default()
        };
        let old = p.clone();
        change(&mut p, Setting::Language(3), &[]);
        assert_eq!(p, old);
        change(&mut p, Setting::Fps, &[]);
        assert_eq!(p.gif_fps, 10);
        change(&mut p, Setting::LowPerformance, &[]);
        assert!(p.low_performance);
        change(&mut p, Setting::EmoteSound, &[]);
        assert!(!p.emote_sound);
    }
}

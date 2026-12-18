use super::{design::*, frame::*, layout, message::*, settings};
use crate::i18n::{Key, tr};
use crate::{
    booth::{Booth, resource_path, world_to_canvas},
    model::Watermark,
    project::RATIOS,
    recorder::Recorder,
};
use macroquad::prelude::*;
mod actor;
mod drag;
mod encoder;
pub(super) use drag::Drag;
pub(super) use encoder::Encoder;

mod fold;
pub(super) use fold::Fold;

#[derive(Default)]
pub(super) struct Studio {
    pub folds: [Fold; 2],
    pub mode: Mode,
    pub section: Section,
    pub format: Format,
    pub ratio: usize,
    pub recorder: Recorder,
    pub encoder: Encoder,
    pub drag: Drag,
}
impl Studio {
    pub fn dimensions(&self, long: u32) -> (u32, u32) {
        let (w, h) = [
            (16, 9),
            (16, 10),
            (4, 3),
            (3, 2),
            (1, 1),
            (4, 5),
            (3, 4),
            (9, 16),
        ][self.ratio];
        (w * long / w.max(h), h * long / w.max(h))
    }
    pub fn live_canvas(s: Vec2) -> Rect {
        Rect::new(0., 0., s.x, s.y)
    }
    pub fn preview_canvas(&self, s: Vec2) -> Rect {
        if self.mode != Mode::Capture {
            return Self::live_canvas(s);
        }
        // The capture tab previews the actual export framing. The live
        // editor camera, by contrast, uses the window's own aspect ratio.
        let (w, h) = self.dimensions(1440);
        layout::fit(s, w as f32 / h as f32)
    }
    pub fn view(&self, f: &mut Frame, b: &Booth, o: &Offsets) {
        let s = f.size;
        if self.mode == Mode::Actors
            && let Some(c) = b.selected()
        {
            let canvas = Self::live_canvas(s);
            let pos = world_to_canvas(c.placement.position, canvas.size());
            f.move_marker = Some(Rect::new(pos.x - 65., pos.y - 52., 130., 104.));
        }
        for (i, (mode, label)) in [
            (Mode::Background, tr(Key::Scenes)),
            (Mode::Actors, tr(Key::Characters)),
            (Mode::Capture, tr(Key::Export)),
        ]
        .into_iter()
        .enumerate()
        {
            f.button(
                Rect::new(38. + 120. * i as f32, 30., 112., 44.),
                label,
                Msg::Mode(mode),
                selected(mode == self.mode),
            );
        }
        for (i, (label, msg)) in [
            (tr(Key::HideUi), Msg::Hide),
            (tr(Key::Project), Msg::Dialog(Modal::Project)),
            (tr(Key::Save), Msg::Save),
            (
                tr(Key::Settings),
                Msg::Dialog(Modal::Settings(Page::General)),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let rect = Rect::new(s.x - 38. - 4. * 104. + GAP + i as f32 * 104., 30., 96., 44.);
            f.panel(rect, Shape::Settings);
            let busy = self.recorder.busy();
            f.label(
                rect,
                label,
                BODY,
                if busy {
                    f.palette.muted
                } else {
                    f.palette.text
                },
            );
            if !busy {
                f.hit(rect, msg);
            }
        }
        let area = Rect::new(38., 94., 244., s.y - 124.);
        match self.mode {
            Mode::Background => backgrounds(f, b, area, o),
            Mode::Actors => actor::view(f, b, area, self.section, o, &self.folds),
            Mode::Capture => self.capture(f, b, area),
        }
    }
    fn capture(&self, f: &mut Frame, b: &Booth, area: Rect) {
        let r = Rect {
            w: 284.,
            h: if self.format == Format::Photo {
                288.
            } else {
                330.
            },
            ..area
        };
        let r = panel(f, r, tr(Key::Export));
        for (i, (fmt, name)) in [
            (Format::Photo, tr(Key::Photo)),
            (Format::Gif, tr(Key::Gif)),
            (Format::Psd, "PSD"),
        ]
        .into_iter()
        .enumerate()
        {
            f.button(
                column(r, 58., i, 3),
                name,
                Msg::Format(fmt),
                selected(fmt == self.format),
            );
        }
        f.button(
            row(r, 104.),
            format!("{}    {}", tr(Key::AspectRatio), RATIOS[self.ratio]),
            Msg::Ratio,
            Tone::Plain,
        );
        let y = 146.;
        let mark = match b.watermark {
            Watermark::Hidden => tr(Key::OffLabel),
            Watermark::Left => tr(Key::BottomLeft),
            Watermark::Right => tr(Key::BottomRight),
        };
        f.button(
            row(r, y),
            format!("{}    {mark}", tr(Key::Watermark)),
            Msg::Watermark,
            Tone::Plain,
        );
        f.button(
            row(r, y + 42.),
            format!(
                "{}    {}",
                tr(Key::Transparent),
                settings::switch(b.transparent)
            ),
            Msg::Transparent,
            if b.backgrounds[b.background].transparency_option {
                selected(b.transparent)
            } else {
                Tone::Disabled
            },
        );
        if self.recorder.busy() {
            f.label(
                row(r, r.h - 96.),
                &self.recorder.progress,
                SMALL,
                f.palette.text,
            );
            f.button(
                row(r, r.h - 54.),
                tr(Key::CancelRecording),
                Msg::Gif,
                Tone::Accent,
            );
            return;
        }
        match self.format {
            Format::Photo => f.button(
                row(r, r.h - 54.),
                tr(Key::TakePhotoF12),
                Msg::Photo,
                Tone::Primary,
            ),
            Format::Psd => {
                f.button(
                    row(r, r.h - 96.),
                    tr(Key::SceneLayers),
                    Msg::Psd,
                    Tone::Primary,
                );
                f.button(
                    row(r, r.h - 54.),
                    tr(Key::DetailedLayersAtlas),
                    Msg::Layers,
                    Tone::Primary,
                );
            }
            Format::Gif => {
                if let Some(reason) = self.encoder.blocker() {
                    f.label(row(r, r.h - 96.), reason, BODY, WHITE);
                    f.button(
                        row(r, r.h - 54.),
                        tr(Key::CheckEncoder),
                        Msg::ProbeEncoder,
                        if self.encoder.checking() {
                            Tone::Disabled
                        } else {
                            Tone::Plain
                        },
                    );
                    return;
                }
                let duration = b
                    .selected()
                    .and_then(|c| {
                        let speed = c.animation.tracks.get(c.animation.control_track)?.speed;
                        (speed > 0.).then(|| c.duration() / speed)
                    })
                    .unwrap_or_default();
                f.label(
                    row(r, r.h - 96.),
                    format!("{}   {duration:.2} s", tr(Key::Duration)),
                    SMALL,
                    f.palette.text,
                );
                f.button(
                    row(r, r.h - 54.),
                    tr(Key::RecordGif),
                    Msg::Gif,
                    enabled(duration > 0.),
                );
            }
        }
    }
}
// Same 20-unit inner margin as the project menu. Rows already include PAD.
fn panel(f: &mut Frame, bounds: Rect, title: &str) -> Rect {
    f.panel(bounds, Shape::Settings);
    let r = Rect {
        x: bounds.x + 8.,
        w: bounds.w - 16.,
        ..bounds
    };
    f.left(row(r, 13.), title, TITLE, WHITE);
    r
}
fn column(r: Rect, y: f32, index: usize, count: usize) -> Rect {
    let line = row(r, y);
    let pitch = (line.w + GAP) / count as f32;
    Rect {
        x: line.x + index as f32 * pitch,
        w: pitch - GAP,
        ..line
    }
}
fn backgrounds(f: &mut Frame, b: &Booth, bounds: Rect, o: &Offsets) {
    let r = panel(f, bounds, tr(Key::SelectScene));
    let area = Rect {
        h: r.h - 74.,
        ..row(r, 54.)
    };
    // Leave room for the outer stroke without changing the card or vertical fade.
    let clip = Rect {
        x: area.x - OUTLINE_MARGIN,
        w: area.w + 2. * OUTLINE_MARGIN,
        ..area
    };
    let window = f.list(List::Backgrounds, clip, b.backgrounds.len(), 148., 1, o);
    for (j, bg) in b
        .backgrounds
        .iter()
        .skip(window.first)
        .take(window.count)
        .enumerate()
    {
        let i = window.first + j;
        let card = Rect {
            y: area.y + 4. + j as f32 * 148. - window.shift,
            h: 140.,
            ..area
        };
        f.shape(
            card,
            Shape::Card,
            if i == b.background {
                SELECTION
            } else {
                CONTROL
            },
        );
        let image = Rect::new(card.x + 6., card.y + 6., card.w - 12., 104.);
        f.paint.push((
            image,
            Paint::Image(
                format!("assets/{}", resource_path(&bg.thumb)),
                Color::new(bg.color[0], bg.color[1], bg.color[2], 1.),
                0.,
                12.,
                None,
                false,
            ),
        ));
        let name = if bg.transparency_option {
            tr(Key::GreenScreen)
        } else {
            bg.img.split('/').nth(1).unwrap_or(&bg.img)
        };
        f.label(
            Rect {
                y: image.bottom(),
                h: 30.,
                ..card
            },
            name,
            BODY,
            WHITE,
        );
        f.tile_hit(card, Msg::Scene(i), Shape::SceneOutline);
    }
    f.end_list(window);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn live_viewport_uses_window_aspect_and_capture_previews_export_ratio() {
        for (ratio, label) in RATIOS.iter().enumerate() {
            let mut studio = Studio {
                ratio,
                ..Default::default()
            };
            let (w, h) = studio.dimensions(1440);
            let (a, b) = label.split_once(':').unwrap();
            assert_eq!(w * b.parse::<u32>().unwrap(), h * a.parse::<u32>().unwrap());
            assert_eq!(w.max(h), 1440);
            for screen in [vec2(1600., 720.), vec2(800., 900.)] {
                let (width, height, _) = layout::dimensions(screen.x, screen.y);
                let s = vec2(width, height);
                for mode in [Mode::Actors, Mode::Background] {
                    studio.mode = mode;
                    assert_eq!(studio.preview_canvas(s), Rect::new(0., 0., s.x, s.y));
                }
                studio.mode = Mode::Capture;
                let canvas = studio.preview_canvas(s);
                assert!(canvas.w <= s.x + 0.01 && canvas.h <= s.y + 0.01);
                assert!((canvas.w / canvas.h - w as f32 / h as f32).abs() < 0.001);
            }
        }
    }
}

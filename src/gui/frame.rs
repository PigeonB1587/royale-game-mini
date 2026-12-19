//! Owned display list. Building it requires no GPU, clock, filesystem or input state.
use super::{design::*, layout, message::*};
use macroquad::prelude::*;

pub(super) const WHEEL_SCALE: f32 = 1.12;
pub(super) const HANDLE_WIDTH: f32 = 64.;
pub(super) const MOVE_ICON: &str = "assets/ui/studio/BoothMoveIcon.png";
pub(super) const EMOTE_HOVER: &str = "assets/ui/studio/EmoteWheelHover.png";
pub(super) const PANEL_ARROW_LEFT: &str = "assets/ui/studio/MainMenuNewsArrowL.png";
pub(super) const PANEL_ARROW_LEFT_HOVER: &str = "assets/ui/studio/MainMenuNewsArrowLHover.png";
pub(super) const PANEL_ARROW_RIGHT: &str = "assets/ui/studio/MainMenuNewsArrowR.png";
pub(super) const PANEL_ARROW_RIGHT_HOVER: &str = "assets/ui/studio/MainMenuNewsArrowRHover.png";

#[derive(Clone)]
pub(super) enum Paint {
    Shape(Shape, Color),
    Text(String, u16, Color, bool, bool),
    Image(String, Color, f32, f32, Option<Color>, bool),
    Solid(Color),
    Clip(bool, f32, f32),
    EndClip,
}
pub(super) struct Hit {
    pub rect: Rect,
    pub msg: Msg,
    pub slider: Option<f32>,
    pub outline: Option<usize>,
    sector: Option<(Vec2, usize)>,
}
impl Hit {
    pub fn radial(&self) -> bool {
        self.sector.is_some()
    }
    pub fn translate(&mut self, delta: Vec2) {
        self.rect.x += delta.x;
        self.rect.y += delta.y;
        if let Some((center, _)) = &mut self.sector {
            *center += delta;
        }
    }
    pub fn contains(&self, p: Vec2) -> bool {
        let Some((center, index)) = self.sector else {
            return self.rect.contains(p);
        };
        let v = p - center;
        let angle = v.x.atan2(-v.y) / std::f32::consts::FRAC_PI_4;
        let sector = angle.round().rem_euclid(8.) as usize;
        (105.0..=210.0).contains(&(v.length() / WHEEL_SCALE))
            && (angle - angle.round()).abs() < 0.45
            && sector == index
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum Tone {
    #[default]
    Plain,
    Selected,
    Primary,
    Accent,
    Disabled,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum List {
    Projects,
    Backgrounds,
    Actors,
    Gear,
    Categories,
    Items,
    Animals,
    Breeds,
    Transform,
    Settings,
    Dlc,
}
#[derive(Clone, Copy)]
pub(super) struct Scroll {
    pub id: List,
    pub area: Rect,
    pub max: f32,
}
impl Scroll {
    pub fn horizontal(self) -> bool {
        matches!(self.id, List::Animals | List::Breeds)
    }
    pub fn axis(self, v: Vec2) -> f32 {
        if self.horizontal() { v.x } else { v.y }
    }
    pub fn page(self) -> f32 {
        self.axis(self.area.size())
    }
    pub fn scrollbar(self, pos: f32) -> Option<(Rect, Rect)> {
        if self.id != List::Dlc || self.max <= 0. {
            return None;
        }
        let track = Rect::new(self.area.right() + 5., self.area.y, 5., self.area.h);
        let h = (track.h * track.h / (track.h + self.max)).max(28.);
        let y = track.y + (track.h - h) * (pos / self.max).clamp(0., 1.);
        Some((track, Rect { y, h, ..track }))
    }
}
#[derive(Default, Clone, Copy)]
struct Offset {
    pos: f32,
    target: f32,
}
#[derive(Default)]
pub(super) struct Offsets([Offset; List::Dlc as usize + 1]);
impl Offsets {
    pub fn get(&self, id: List) -> f32 {
        self.0[id as usize].pos
    }
    pub fn set(&mut self, id: List, value: usize) {
        let pos = value as f32;
        self.0[id as usize] = Offset { pos, target: pos };
    }
    pub fn shift(&mut self, s: Scroll, delta: f32, drag: bool) {
        let v = &mut self.0[s.id as usize];
        let start = if drag { v.pos } else { v.target };
        v.target = (start.min(s.max) + delta).clamp(0., s.max);
        if drag {
            v.pos = v.target;
        }
    }
    pub fn tick(&mut self, dt: f32) {
        for v in &mut self.0 {
            v.pos += (v.target - v.pos) * (1. - (-16. * dt).exp());
            if (v.target - v.pos).abs() < 0.05 {
                v.pos = v.target;
            }
        }
    }
}
pub(super) struct Window {
    pub first: usize,
    pub count: usize,
    pub shift: f32,
    pub progress: f32,
    area: Rect,
    hit: usize,
}
pub(super) struct Frame {
    pub emote_wheel: Option<EmoteWheel>,
    pub inventory: Option<(usize, usize, usize)>,
    pub item_info: Option<std::ops::Range<usize>>,
    pub size: Vec2,
    pub palette: Palette,
    pub paint: Vec<(Rect, Paint)>,
    pub move_marker: Option<Rect>,
    pub hits: Vec<Hit>,
    pub panels: Vec<Rect>,
    pub scroll: Vec<Scroll>,
    pub modal: bool,
    pub overlay: usize,
}
impl Frame {
    pub fn new(size: Vec2) -> Self {
        Self {
            emote_wheel: None,
            inventory: None,
            item_info: None,
            size,
            palette: Palette::new(),
            paint: vec![],
            move_marker: None,
            hits: vec![],
            panels: vec![],
            scroll: vec![],
            modal: false,
            overlay: 0,
        }
    }
    pub fn shape(&mut self, r: Rect, s: Shape, c: Color) {
        self.paint.push((r, Paint::Shape(s, c)));
    }
    pub fn panel(&mut self, r: Rect, s: Shape) {
        self.panels.push(r);
        let mut color = self.palette.panel;
        if self.modal {
            color.a = if s == Shape::Settings { 0.86 } else { 0.95 };
        }
        if s == Shape::Settings {
            color.a = 0.86;
        }
        self.shape(r, s, color);
    }
    pub fn compact_dialog(&mut self, w: f32, h: f32) -> Rect {
        self.begin_modal();
        let r = layout::center(self.size, w, h);
        self.panel(r, Shape::Settings);
        Rect {
            x: r.x + 8.,
            w: r.w - 16.,
            ..r
        }
    }
    pub fn dialog(&mut self, w: f32, h: f32) -> Rect {
        self.begin_modal();
        let r = layout::center(self.size, w, h);
        self.panel(r, Shape::Panel);
        r
    }
    pub fn begin_modal(&mut self) {
        self.emote_wheel = None;
        self.overlay = self.paint.len();
        self.modal = true;
        self.hits.clear();
        self.scroll.clear();
        self.panels.clear();
        self.paint.push((
            Rect::new(0., 0., self.size.x, self.size.y),
            Paint::Solid(DIM),
        ));
    }
    pub fn label(&mut self, r: Rect, t: impl Into<String>, size: u16, c: Color) {
        self.paint
            .push((r, Paint::Text(t.into(), size, c, false, size >= BODY)));
    }
    pub fn left(&mut self, r: Rect, t: impl Into<String>, size: u16, c: Color) {
        self.paint
            .push((r, Paint::Text(t.into(), size, c, true, size >= BODY)));
    }
    pub fn left_bold(&mut self, r: Rect, t: impl Into<String>, size: u16, c: Color) {
        self.paint
            .push((r, Paint::Text(t.into(), size, c, true, true)));
    }
    pub fn title(&mut self, r: Rect, t: impl Into<String>) {
        self.label(r, t, TITLE, self.palette.text);
    }
    pub fn image(&mut self, r: Rect, key: impl Into<String>) {
        self.art(r, key, WHITE, 0.);
    }
    pub fn art(&mut self, r: Rect, key: impl Into<String>, c: Color, rot: f32) {
        self.paint
            .push((r, Paint::Image(key.into(), c, rot, 0., None, false)));
    }
    pub fn panel_control(&mut self, r: Rect, right: bool, hover: bool, angle: f32) {
        let key = match (right, hover) {
            (false, false) => PANEL_ARROW_LEFT,
            (false, true) => PANEL_ARROW_LEFT_HOVER,
            (true, false) => PANEL_ARROW_RIGHT,
            (true, true) => PANEL_ARROW_RIGHT_HOVER,
        };
        self.art(r, key, WHITE, angle);
    }
    pub fn tile_backing(
        &mut self,
        r: Rect,
        key: impl Into<String>,
        tint: Color,
        placeholder: Color,
    ) {
        self.paint.push((
            r,
            Paint::Image(key.into(), tint, 0., 0., Some(placeholder), false),
        ));
    }
    pub fn thumbnail(&mut self, r: Rect, key: String, radius: f32) {
        self.paint
            .push((r, Paint::Image(key, WHITE, 0., radius, None, false)));
    }
    pub fn tile_hit(&mut self, rect: Rect, msg: Msg, shape: Shape) {
        self.hit(rect, msg);
        self.hits.last_mut().unwrap().outline = Some(self.paint.len());
        self.shape(
            layout::inset(rect, -OUTLINE_MARGIN),
            shape,
            Color { a: 0., ..WHITE },
        );
    }
    pub fn hit(&mut self, r: Rect, msg: Msg) {
        self.hits.push(Hit {
            rect: r,
            msg,
            slider: None,
            outline: None,
            sector: None,
        });
    }
    pub fn wedge(&mut self, rect: Rect, center: Vec2, index: usize) {
        self.hits.push(Hit {
            rect,
            msg: Msg::Gear(index),
            slider: None,
            outline: None,
            sector: Some((center, index % 8)),
        });
    }
    pub fn button(&mut self, r: Rect, text: impl Into<String>, msg: Msg, tone: Tone) {
        let size = BODY;
        let (fill, ink) = match tone {
            Tone::Plain => (self.palette.control, self.palette.text),
            Tone::Disabled => (self.palette.control, self.palette.muted),
            Tone::Selected => (SELECTION, ON_SELECTION),
            Tone::Primary => (MINT, WHITE),
            Tone::Accent => (FLAME, WHITE),
        };
        self.shape(r, Shape::Button, fill);
        self.label(r, text, size, ink);
        if tone != Tone::Disabled {
            self.hit(r, msg);
        }
    }
    pub fn search(&mut self, r: Rect, query: &str, hint: &str, prompt: Prompt) {
        self.shape(r, Shape::Button, self.palette.control);
        self.image(
            Rect::new(r.x + 15., r.center().y - 10., 20., 20.),
            "assets/ui/studio/Search.png",
        );
        self.left(
            Rect::new(r.x + 46., r.y, r.w - 62., r.h),
            if query.is_empty() { hint } else { query },
            BODY,
            WHITE,
        );
        self.hit(r, Msg::Prompt(prompt));
    }
    pub fn slider(&mut self, r: Rect, name: &str, field: Field, value: f32, min: f32, max: f32) {
        let t = ((value - min) / (max - min)).clamp(0., 1.);
        self.shape(r, Shape::Button, color_u8!(56, 59, 62, 245));
        let label_width = 90.;
        self.left(
            Rect::new(r.x + 14., r.y, label_width - 18., r.h),
            name,
            BODY,
            WHITE,
        );
        let track = Rect::new(
            r.x + label_width,
            r.y + 3.,
            r.w - label_width - 3.,
            r.h - 6.,
        );
        self.shape(track, Shape::Button, CONTROL);
        let rail = layout::inset(track, 3.);
        let dx = (rail.w - HANDLE_WIDTH) * t;
        self.shape(
            Rect {
                w: dx + HANDLE_WIDTH,
                ..rail
            },
            Shape::Button,
            color_u8!(206, 209, 211, 255),
        );
        let handle = Rect {
            x: rail.x + dx,
            w: HANDLE_WIDTH,
            ..rail
        };
        self.shape(handle, Shape::Button, WHITE);
        let text = match field {
            Field::Level => format!("{value:.0}"),
            Field::Shadow => format!("{:.0}%", value * 100.),
            _ => format!("{value:.2}"),
        };
        self.label(handle, text, BODY, INK);
        self.hits.push(Hit {
            rect: track,
            msg: Msg::Adjust(field),
            slider: Some(t),
            outline: None,
            sector: None,
        });
    }
    pub fn list(
        &mut self,
        id: List,
        area: Rect,
        count: usize,
        pitch: f32,
        lanes: usize,
        offsets: &Offsets,
    ) -> Window {
        let mut scroll = Scroll { id, area, max: 0. };
        let span = scroll.page();
        let max = (count.div_ceil(lanes) as f32 * pitch - span).max(0.);
        let pos = offsets.get(id).min(max);
        scroll.max = max;
        if max > 0. {
            self.scroll.push(scroll);
            if let Some((track, thumb)) = scroll.scrollbar(pos) {
                self.shape(track, Shape::Button, self.palette.control);
                self.shape(thumb, Shape::Button, self.palette.muted);
            }
        }
        self.paint.push((
            area,
            Paint::Clip(scroll.horizontal(), pos.min(22.), (max - pos).min(22.)),
        ));
        Window {
            first: (pos / pitch).floor() as usize * lanes,
            count: ((span / pitch).ceil() as usize + 1) * lanes,
            shift: pos % pitch,
            progress: if max > 0. { pos / max } else { 0. },
            area,
            hit: self.hits.len(),
        }
    }
    pub fn end_list(&mut self, w: Window) {
        self.paint.push((w.area, Paint::EndClip));
        let mut i = 0;
        self.hits.retain_mut(|h| {
            i += 1;
            if i <= w.hit {
                return true;
            }
            if let Some(r) = h.rect.intersect(w.area) {
                h.rect = r;
                r.w > 1. && r.h > 1.
            } else {
                false
            }
        });
    }
}

pub(super) struct EmoteWheel {
    pub caption: usize,
    pub slices: Vec<EmoteSlice>,
}

pub(super) struct EmoteSlice {
    pub index: usize,
    pub backing: usize,
    pub highlight: usize,
    pub name: String,
}

impl EmoteWheel {
    pub fn highlight(&self, paint: &mut [(Rect, Paint)], index: usize) {
        if let Some(slice) = self.slices.iter().find(|s| s.index == index) {
            let alpha = match &paint[slice.backing].1 {
                Paint::Image(_, c, ..) => c.a,
                _ => return,
            };
            if let Paint::Image(_, c, ..) = &mut paint[slice.highlight].1 {
                c.a = alpha;
            }
            if let Paint::Text(text, ..) = &mut paint[self.caption].1 {
                text.clone_from(&slice.name);
            }
        }
    }
}
pub(super) fn selected(on: bool) -> Tone {
    if on { Tone::Selected } else { Tone::Plain }
}
pub(super) fn enabled(on: bool) -> Tone {
    if on { Tone::Primary } else { Tone::Disabled }
}
pub(super) fn row(r: Rect, y: f32) -> Rect {
    Rect::new(r.x + PAD, r.y + y, r.w - 2. * PAD, ROW)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn horizontal_drag_interrupts_wheel_and_clips_partial_cards() {
        let mut offsets = Offsets::default();
        let area = Rect::new(100., 100., 200., 400.);
        let scroll = Scroll {
            id: List::Animals,
            area,
            max: 300.,
        };
        offsets.shift(scroll, 200., false);
        offsets.tick(0.016);
        let pos = offsets.get(List::Animals);
        assert!(pos > 0. && pos < 100.);
        offsets.shift(scroll, 125.5 - pos, true);
        offsets.tick(1.);
        let mut f = Frame::new(MIN);
        let w = f.list(List::Animals, area, 20, 100., 4, &offsets);
        assert_eq!(w.first, 4);
        let x = area.x - w.shift;
        f.hit(Rect::new(x, 100., 100., 100.), Msg::Item(4));
        f.hit(Rect::new(x + 300., 100., 100., 100.), Msg::Item(16));
        f.end_list(w);
        assert_eq!(f.hits.len(), 1);
        assert_eq!(f.hits[0].rect, Rect::new(100., 100., 74.5, 100.));
    }
    #[test]
    fn moving_wheel_keeps_empty_center_and_gaps_inactive() {
        let mut f = Frame::new(MIN);
        f.wedge(Rect::default(), Vec2::ZERO, 0);
        let h = &mut f.hits[0];
        let center = vec2(500., 300.);
        h.translate(center);
        assert!(h.contains(center - Vec2::Y * 155.));
        assert!(!h.contains(center));
        assert!(!h.contains(center + vec2(60., -145.)));
    }
}

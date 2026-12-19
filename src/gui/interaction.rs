use super::{frame::*, layout, message::Msg};
use macroquad::prelude::*;

#[derive(Default)]
enum Gesture {
    #[default]
    Idle,
    Press(Vec2, Option<Msg>, Option<Scroll>),
    Scrolling(Vec2, Scroll),
    Scrollbar(Scroll, f32),
    Tint(bool),
    Slider(Rect, Msg),
}
#[derive(Default)]
pub(super) struct Router {
    focus: Option<Msg>,
    restore: Option<Msg>,
    modal: bool,
    gesture: Gesture,
    page_focus: Option<List>,
}
pub(super) type Event = (Msg, f32);
fn navigable(msg: Msg) -> bool {
    !matches!(msg, Msg::Item(_) | Msg::Species(_) | Msg::PickTint(..))
}
impl Router {
    pub fn focus(&self) -> Option<Msg> {
        self.focus
    }
    pub fn focus_rect(&self, f: &Frame) -> Option<Rect> {
        f.hits
            .iter()
            .find(|h| Some(h.msg) == self.focus && !h.radial())
            .map(|h| h.rect)
    }
    fn sync(&mut self, f: &Frame) {
        if f.modal != self.modal {
            self.page_focus = None;
            self.gesture = Gesture::Idle;
            self.focus = if f.modal {
                self.restore = self.focus;
                f.hits.iter().find(|h| navigable(h.msg)).map(|h| h.msg)
            } else {
                self.restore.take()
            };
            self.modal = f.modal;
        }
        if let Some(id) = self.page_focus.take()
            && let Some(s) = f.scroll.iter().find(|s| s.id == id)
        {
            self.focus = f
                .hits
                .iter()
                .find(|h| navigable(h.msg) && s.area.contains(h.rect.center()))
                .map(|h| h.msg);
        }
        if !f.hits.iter().any(|h| Some(h.msg) == self.focus) {
            self.focus = None;
        }
    }
    fn advance(&mut self, f: &Frame, back: bool) {
        let n = f.hits.len();
        if n == 0 {
            return;
        }
        let pos = f.hits.iter().position(|h| Some(h.msg) == self.focus);
        let next = match (pos, back) {
            (None, false) => 0,
            (None, true) => n - 1,
            (Some(i), true) => (i + n - 1) % n,
            (Some(i), false) => (i + 1) % n,
        };
        self.focus = (0..n)
            .map(|offset| {
                f.hits[if back {
                    (next + n - offset) % n
                } else {
                    (next + offset) % n
                }]
                .msg
            })
            .find(|&m| navigable(m));
    }
    pub fn route(&mut self, f: &Frame, offsets: &mut Offsets) -> Option<Event> {
        self.sync(f);
        if is_key_pressed(KeyCode::Escape) {
            self.gesture = Gesture::Idle;
            return Some((Msg::Back, 0.));
        }
        let focused = f.hits.iter().find(|h| Some(h.msg) == self.focus);
        let left = is_key_pressed(KeyCode::Left);
        let right = is_key_pressed(KeyCode::Right);
        if let Some(h) = focused
            && let Some(v) = h.slider
            && (left || right)
        {
            return Some((h.msg, (v + if left { -0.01 } else { 0.01 }).clamp(0., 1.)));
        }
        if is_key_pressed(KeyCode::Tab)
            || left
            || right
            || is_key_pressed(KeyCode::Down)
            || is_key_pressed(KeyCode::Up)
        {
            self.advance(
                f,
                left || is_key_pressed(KeyCode::Up)
                    || is_key_down(KeyCode::LeftShift)
                    || is_key_down(KeyCode::RightShift),
            );
            return None;
        }
        if (is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space))
            && let Some(h) = focused
        {
            return Some((h.msg, h.slider.unwrap_or_default()));
        }
        let pos = layout::mouse();
        let list = f.scroll.iter().copied().find(|s| {
            s.area.contains(pos)
                || s.scrollbar(offsets.get(s.id))
                    .is_some_and(|(track, _)| layout::inset(track, -5.).contains(pos))
        });
        let (x, y) = mouse_wheel();
        let wheel = if list.is_some_and(Scroll::horizontal) && x.abs() > y.abs() {
            x
        } else {
            y
        };
        if wheel != 0.
            && let Some(s) = list
        {
            offsets.shift(s, -wheel.clamp(-4., 4.) * 66., false);
            return None;
        }
        if is_key_pressed(KeyCode::PageUp) || is_key_pressed(KeyCode::PageDown) {
            let active = focused
                .and_then(|h| f.scroll.iter().find(|s| s.area.contains(h.rect.center())))
                .copied();
            if let Some(s) = active.or(list).or_else(|| f.scroll.last().copied()) {
                offsets.shift(
                    s,
                    if is_key_pressed(KeyCode::PageDown) {
                        s.page()
                    } else {
                        -s.page()
                    },
                    false,
                );
                self.page_focus = Some(s.id);
            }
            return None;
        }
        self.pointer(f, pos, list, offsets)
    }
    fn pointer(
        &mut self,
        f: &Frame,
        pos: Vec2,
        list: Option<Scroll>,
        offsets: &mut Offsets,
    ) -> Option<Event> {
        let hit = f.hits.iter().rev().find(|h| h.contains(pos));
        let msg = hit.map(|h| h.msg);
        if is_mouse_button_pressed(MouseButton::Left) {
            self.focus = None;
            self.gesture = match hit {
                None if let Some(s) = list
                    && pos.x >= s.area.right()
                    && let Some((_, thumb)) = s.scrollbar(offsets.get(s.id)) =>
                {
                    let grab = if (thumb.y..=thumb.bottom()).contains(&pos.y) {
                        pos.y - thumb.y
                    } else {
                        thumb.h / 2.
                    };
                    Gesture::Scrollbar(s, grab)
                }
                Some(h) if matches!(h.msg, Msg::PickTint(..)) => {
                    Gesture::Tint(matches!(h.msg, Msg::PickTint(true, ..)))
                }
                Some(h) if h.slider.is_some() => {
                    let mut travel = h.rect;
                    travel.x += 3. + HANDLE_WIDTH * 0.5;
                    travel.w -= 6. + HANDLE_WIDTH;
                    let offset = pos.x - (travel.x + h.slider.unwrap_or_default() * travel.w);
                    if offset.abs() <= HANDLE_WIDTH * 0.5 {
                        travel.x += offset;
                    }
                    Gesture::Slider(travel, h.msg)
                }
                _ => Gesture::Press(pos, msg, list),
            };
        }
        if let Gesture::Tint(hue) = self.gesture {
            if !is_mouse_button_down(MouseButton::Left) {
                self.gesture = Gesture::Idle;
            }
            let rect = f
                .hits
                .iter()
                .find(|h| h.msg == Msg::PickTint(hue, 0, 0))?
                .rect;
            let uv = ((pos - rect.point()) / rect.size()).clamp(Vec2::ZERO, Vec2::ONE) * 65535.;
            return Some((
                Msg::PickTint(hue, uv.x.round() as u16, uv.y.round() as u16),
                0.,
            ));
        }
        if is_mouse_button_released(MouseButton::Left) {
            if let Gesture::Press(start, pressed, _) = std::mem::take(&mut self.gesture)
                && start.distance(pos) < GAP
                && pressed == msg
            {
                if let Some(m) = msg {
                    return Some((m, 0.));
                }
                if f.modal
                    && !f
                        .panels
                        .iter()
                        .any(|p| p.contains(pos) || p.contains(start))
                {
                    return Some((Msg::Back, 0.));
                }
            }
        } else if is_mouse_button_down(MouseButton::Left) {
            match self.gesture {
                Gesture::Scrollbar(s, grab) => {
                    let pos_before = offsets.get(s.id).min(s.max);
                    let (track, thumb) = s.scrollbar(pos_before)?;
                    let target = (pos.y - grab - track.y) * s.max / (track.h - thumb.h);
                    offsets.shift(s, target - pos_before, true);
                }
                Gesture::Slider(r, m) => return Some((m, ((pos.x - r.x) / r.w).clamp(0., 1.))),
                Gesture::Press(start, _, Some(s)) | Gesture::Scrolling(start, s)
                    if matches!(self.gesture, Gesture::Scrolling(..))
                        || s.axis(start - pos).abs() > GAP =>
                {
                    offsets.shift(s, s.axis(start - pos), true);
                    self.gesture = Gesture::Scrolling(pos, s);
                }
                _ => {}
            }
        } else {
            self.gesture = Gesture::Idle;
        }
        None
    }
}
use super::design::GAP;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dynamic_cards_remain_clickable_but_skip_focus_in_both_directions() {
        let mut f = Frame::new(vec2(1280., 720.));
        for msg in [Msg::Back, Msg::Species(0), Msg::Item(13), Msg::Clear] {
            f.hit(Rect::new(0., 0., 50., 50.), msg);
        }
        let mut router = Router::default();
        router.advance(&f, false);
        router.advance(&f, false);
        assert_eq!(router.focus(), Some(Msg::Clear));
        router.advance(&f, true);
        assert_eq!(router.focus(), Some(Msg::Back));
        f.hits.retain(|h| matches!(h.msg, Msg::Item(_)));
        router.sync(&f);
        router.advance(&f, false);
        assert_eq!(router.focus(), None);
        assert!(f.hits[0].contains(vec2(12., 12.)));
    }
    #[test]
    fn radial_hit_covers_outer_edge_but_excludes_hole_and_empty_slots() {
        let mut frame = Frame::new(vec2(1280., 720.));
        let center = frame.size / 2.;
        for i in 8..15 {
            frame.wedge(Rect::default(), center, i);
        }
        let hit = |p| {
            frame
                .hits
                .iter()
                .find(|h| h.contains(center + p))
                .map(|h| h.msg)
        };
        assert_eq!(hit(vec2(0., -210.)), Some(Msg::Gear(8)));
        assert_eq!(hit(vec2(-190., 0.)), Some(Msg::Gear(14)));
        assert_eq!(hit(Vec2::ZERO), None);
        assert_eq!(hit(vec2(-108., -108.)), None);
    }
    #[test]
    fn radial_focus_survives_sync_without_a_rectangular_outline() {
        let mut frame = Frame::new(vec2(1280., 720.));
        frame.begin_modal();
        frame.wedge(Rect::default(), frame.size * 0.5, 8);
        let mut router = Router::default();
        router.sync(&frame);
        assert_eq!(router.focus(), Some(Msg::Gear(8)));
        assert_eq!(router.focus_rect(&frame), None);
    }

    #[test]
    fn modal_traps_focus_skips_disabled_and_restores() {
        let mut base = Frame::new(vec2(1280., 720.));
        let r = Rect::new(1., 2., 3., 4.);
        base.hit(r, Msg::Save);
        let mut router = Router::default();
        router.advance(&base, false);
        let mut modal = Frame::new(base.size);
        modal.dialog(200., 150.);
        modal.hit(r, Msg::Discard);
        modal.button(r, "", Msg::Gif, Tone::Disabled);
        modal.hit(r, Msg::Back);
        router.sync(&modal);
        router.advance(&modal, true);
        assert_eq!(router.focus, Some(Msg::Back));
        router.advance(&modal, false);
        assert_eq!(router.focus, Some(Msg::Discard));
        router.sync(&base);
        assert_eq!(router.focus, Some(Msg::Save));
    }
}

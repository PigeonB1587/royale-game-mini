use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum OverlayPhase {
    #[default]
    Closed,
    Opening,
    Closing,
}

#[derive(Default)]
pub(super) struct Motion {
    page: Option<(Mode, Section, bool, bool)>,
    elapsed: f32,
    last: Vec<(Rect, Paint)>,
    level: f32,
    phase: OverlayPhase,
}
impl Motion {
    pub fn navigate(&mut self, f: &mut Frame, studio: &Studio, screen: &Screen, dt: f32) {
        if let Screen::Wardrobe(style) = screen
            && !f.modal
            && let Some((offset, alpha)) = style.lab_motion()
        {
            slide(&mut f.paint, offset, alpha);
            f.hits.clear();
            f.scroll.clear();
            return;
        }
        let tab = f.inventory.map(|i| i.0);
        let page = (
            studio.mode,
            studio.section,
            tab.is_some(),
            matches!(screen, Screen::Hub),
        );
        if self.page != Some(page) {
            self.elapsed = 0.;
            self.page = Some(page);
        }
        self.elapsed += dt.min(0.05);
        if f.modal || self.elapsed >= CLOSED {
            return;
        }
        let (start, end) = f
            .inventory
            .map_or((0, f.paint.len()), |(_, start, end)| (start, end));
        let alpha = 1. - (1. - self.elapsed / CLOSED).powi(3);
        let dy = if tab.is_some() {
            0.
        } else {
            24. * (1. - alpha)
        };
        slide(&mut f.paint[start..end], vec2(0., dy), alpha);
        for h in &mut f.hits {
            if tab.is_none()
                || !matches!(
                    h.msg,
                    Msg::Room(_) | Msg::Group(_) | Msg::Back | Msg::Dialog(_)
                )
            {
                h.translate(vec2(0., dy));
            }
        }
        for s in &mut f.scroll {
            s.area.y += dy;
        }
        for r in &mut f.panels {
            r.y += dy;
        }
    }
    pub fn closing(&self) -> bool {
        self.phase == OverlayPhase::Closing
    }
    pub fn update(&mut self, f: &mut Frame, dt: f32) {
        let delta = dt.min(0.05) / CLOSED;
        if self.phase == OverlayPhase::Closing && f.modal {
            self.phase = OverlayPhase::Opening;
            self.level = (self.level + delta).min(1.);
            self.last.clear();
            self.last.extend_from_slice(&f.paint[f.overlay..]);
        } else if self.phase == OverlayPhase::Closing {
            self.level = (self.level - delta).max(0.);
            if self.level == 0. {
                self.last.clear();
                self.phase = OverlayPhase::Closed;
                return;
            }
            self.append_snapshot(f);
        } else if f.modal {
            self.phase = OverlayPhase::Opening;
            self.level = (self.level + delta).min(1.);
            self.last.clear();
            self.last.extend_from_slice(&f.paint[f.overlay..]);
        } else if self.phase == OverlayPhase::Opening && self.level > 0. {
            self.phase = OverlayPhase::Closing;
            self.level = (self.level - delta).max(0.);
            if self.level == 0. {
                self.last.clear();
                self.phase = OverlayPhase::Closed;
                return;
            }
            self.append_snapshot(f);
        } else {
            return;
        }
        let (alpha, dy) = if self.phase == OverlayPhase::Closing {
            let progress = 1. - self.level;
            (1. - ease_in(progress), 24. * ease_in(progress))
        } else {
            let eased = ease_out(self.level);
            (eased, 24. * (1. - eased))
        };
        for h in &mut f.hits {
            h.translate(vec2(0., dy));
        }
        for s in &mut f.scroll {
            s.area.y += dy;
        }
        for r in &mut f.panels {
            r.y += dy;
        }
        for (r, paint) in &mut f.paint[f.overlay..] {
            if !matches!(paint, Paint::Solid(_)) {
                r.y += dy;
            }
            match paint {
                Paint::Clip(..) | Paint::EndClip => {}
                Paint::Shape(_, color)
                | Paint::Image(_, color, ..)
                | Paint::Solid(color)
                | Paint::Text(_, _, color, ..) => color.a *= alpha,
            }
        }
    }
    fn append_snapshot(&self, f: &mut Frame) {
        f.overlay = f.paint.len();
        f.paint.extend_from_slice(&self.last);
        f.hits.clear();
        f.scroll.clear();
        f.modal = true;
    }
}
fn ease_in(t: f32) -> f32 {
    t.clamp(0., 1.).powi(3)
}
fn ease_out(t: f32) -> f32 {
    1. - ease_in(1. - t)
}
fn slide(paint: &mut [(Rect, Paint)], delta: Vec2, alpha: f32) {
    for (r, p) in paint {
        if !matches!(p, Paint::Solid(_)) {
            r.x += delta.x;
            r.y += delta.y;
        }
        match p {
            Paint::Shape(_, c)
            | Paint::Image(_, c, ..)
            | Paint::Text(_, _, c, ..)
            | Paint::Solid(c) => c.a *= alpha,
            _ => {}
        }
    }
}
pub(super) fn pointer(f: &mut Frame, screen: &Screen, p: Vec2, focus: Option<Msg>) {
    if let Some(h) = f
        .hits
        .iter()
        .rev()
        .find(|h| h.contains(p) && h.slider.is_none())
    {
        if matches!(h.msg, Msg::PickTint(..)) {
            return;
        }
        let r = h.rect;
        if let Some(i) = h.outline
            && let Paint::Shape(_, color) = &mut f.paint[i].1
        {
            color.a = 1.;
        }
        if let (Screen::Wardrobe(style), Msg::Item(i)) = (screen, h.msg) {
            if let Some(range) = f.item_info.take() {
                f.paint.drain(range);
            }
            style.info(f, i);
            return;
        }
        if matches!(h.msg, Msg::Species(_) | Msg::Scene(_)) {
            return;
        }
        if let Msg::Gear(i) = h.msg {
            if h.radial() {
                if let Some(wheel) = &f.emote_wheel {
                    wheel.highlight(&mut f.paint, i);
                }
                return;
            }

            return;
        }
        let down = is_mouse_button_down(MouseButton::Left);
        let tint = if down {
            Color { a: 0.22, ..BLACK }
        } else {
            Color { a: 0.10, ..WHITE }
        };
        f.shape(
            r,
            if matches!(h.msg, Msg::Select(_)) {
                Shape::Card
            } else {
                Shape::Button
            },
            tint,
        );
    } else if let (Some(wheel), Some(Msg::Gear(i))) = (&f.emote_wheel, focus) {
        wheel.highlight(&mut f.paint, i);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn emote_hover_uses_the_translated_sector_and_modal_opacity() {
        let mut f = Frame::new(MIN);
        f.begin_modal();
        let center = vec2(300., 300.);
        let art = Rect::new(227., 90., 146., 106.);
        let backing = f.paint.len();
        f.art(art, "backing", WHITE, 0.);
        let highlight = f.paint.len();
        f.art(art, EMOTE_HOVER, Color { a: 0., ..WHITE }, 0.);
        let caption = f.paint.len();
        f.label(Rect::new(200., 280., 200., 40.), "选择表情", BODY, WHITE);
        f.wedge(art, center, 8);
        f.emote_wheel = Some(EmoteWheel {
            caption,
            slices: vec![EmoteSlice {
                index: 8,
                backing,
                highlight,
                name: "欢笑".into(),
            }],
        });
        Motion::default().update(&mut f, 0.025);
        let translated = f.hits[0].rect.center();
        assert!(translated.y > art.center().y);
        pointer(&mut f, &Screen::Studio, center, None);
        assert!(matches!(&f.paint[caption].1, Paint::Text(s, ..) if s == "选择表情"));
        pointer(&mut f, &Screen::Studio, translated, None);
        assert!(matches!(&f.paint[caption].1, Paint::Text(s, ..) if s == "欢笑"));
        assert_eq!(f.paint[backing].0, f.paint[highlight].0);
        assert!(matches!(f.paint[highlight].1, Paint::Image(_, c, ..) if c.a > 0. && c.a < 1.));
    }

    #[test]
    fn closing_traps_clicks_and_reopening_reverses_fade() {
        let mut motion = Motion::default();
        let mut f = Frame::new(MIN);
        f.dialog(400., 320.);
        motion.update(&mut f, 0.05);
        let initial = motion.level;
        let mut base = Frame::new(MIN);
        base.hit(Rect::default(), Msg::Save);
        motion.update(&mut base, 0.02);
        assert!(motion.closing() && base.hits.is_empty() && motion.level < initial);
        assert!(base.paint[1].0.y > f.paint[1].0.y);
        let first_close_y = base.paint[1].0.y;
        let mut next = Frame::new(MIN);
        motion.update(&mut next, 0.02);
        assert!(next.paint[1].0.y > first_close_y);
        let closing_level = motion.level;
        let mut reopened = Frame::new(MIN);
        reopened.dialog(400., 320.);
        motion.update(&mut reopened, 0.02);
        assert!(!motion.closing());
        assert!(motion.level > closing_level);
    }
}

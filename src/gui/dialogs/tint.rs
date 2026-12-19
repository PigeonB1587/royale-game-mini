use super::*;
use crate::i18n::{Key, tr};

// Preserve the missing hue of greys and the missing saturation of black.
pub(in crate::gui) fn hsv([r, g, b, _]: [f32; 4], memory: [f32; 2]) -> [f32; 3] {
    let v = r.max(g).max(b);
    let delta = v - r.min(g).min(b);
    if delta == 0. {
        return [memory[0], if v == 0. { memory[1] } else { 0. }, v];
    }
    let sector = if v == r {
        (g - b) / delta
    } else if v == g {
        2. + (b - r) / delta
    } else {
        4. + (r - g) / delta
    };
    let h = sector.rem_euclid(6.) / 6.;
    [
        if h == 0. && memory[0] == 1. { 1. } else { h },
        delta / v,
        v,
    ]
}
fn rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    // Each channel peaks two sectors after the previous one on the hue wheel.
    [0., 2., 4.].map(|peak| {
        let distance = (6. * h - peak).abs();
        let drop = (distance.min(6. - distance) - 1.).clamp(0., 1.);
        v * (1. - s * drop)
    })
}
pub(in crate::gui) fn pick(color: &mut [f32; 4], memory: &mut [f32; 2], hue: bool, x: u16, y: u16) {
    let [mut h, mut s, mut v] = hsv(*color, *memory);
    let x = f32::from(x) / 65535.;
    if hue {
        h = x;
    } else {
        s = x;
        v = 1. - f32::from(y) / 65535.;
    }
    *memory = [h, s];
    color[..3].copy_from_slice(&rgb(h, s, v));
}
fn marker(f: &mut Frame, pos: Vec2, color: Color) {
    for (radius, c) in [(10., INK), (8.5, WHITE), (6., color)] {
        f.shape(
            Rect::new(pos.x - radius, pos.y - radius, 2. * radius, 2. * radius),
            Shape::Button,
            c,
        );
    }
}
pub(super) fn view(f: &mut Frame, color: [f32; 4], memory: [f32; 2]) {
    let r = f.compact_dialog(644., 366.);
    f.left(row(r, 12.), tr(Key::RgbColor), TITLE, WHITE);
    let [h, s, v] = hsv(color, memory);
    let [red, green, blue, a] = color;
    let [cr, cg, cb] = rgb(h, 1., 1.);
    let pure = Color::new(cr, cg, cb, 1.);
    let area = Rect::new(r.x + 12., r.y + 60., 280., 220.);
    let strip = Rect::new(area.x, area.bottom() + 16., 280., 24.);
    f.shape(area, Shape::CardFill, pure);
    f.image(area, "assets/ui/studio/TintSurface.png");
    f.image(strip, "assets/ui/studio/TintHue.png");
    marker(
        f,
        vec2(area.x + s * area.w, area.y + (1. - v) * area.h),
        Color::new(red, green, blue, 1.),
    );
    marker(f, vec2(strip.x + h * strip.w, strip.center().y), pure);
    let right = Rect::new(area.right() + 10., r.y, 326., r.h);
    let preview = row(right, 60.);
    f.shape(preview, Shape::Button, CONTROL);
    f.shape(preview, Shape::Button, Color::new(red, green, blue, a));
    for (i, name) in [
        tr(Key::Red),
        tr(Key::Green),
        tr(Key::Blue),
        tr(Key::Opacity),
    ]
    .into_iter()
    .enumerate()
    {
        f.slider(
            Rect {
                h: 38.,
                ..row(right, 104. + i as f32 * 46.)
            },
            name,
            Field::Tint(i),
            color[i],
            0.,
            1.,
        );
    }
    f.button(row(right, 312.), tr(Key::Done), Msg::Back, Tone::Primary);
    f.hit(area, Msg::PickTint(false, 0, 0));
    f.hit(strip, Msg::PickTint(true, 0, 0));
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hue_strip_matches_rgb_primaries_and_secondaries() {
        for (i, expected) in [
            [1., 0., 0.],
            [1., 1., 0.],
            [0., 1., 0.],
            [0., 1., 1.],
            [0., 0., 1.],
            [1., 0., 1.],
            [1., 0., 0.],
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(rgb(i as f32 / 6., 1., 1.), expected);
        }
    }
    #[test]
    fn hue_survives_white_and_black() {
        let mut c = [1., 1., 1., 0.4];
        let mut mem = [0.; 2];
        pick(&mut c, &mut mem, true, 21845, 0);
        assert_eq!(c, [1., 1., 1., 0.4]);
        pick(&mut c, &mut mem, false, 65535, 65535);
        assert_eq!(hsv(c, mem), [1. / 3., 1., 0.]);
        pick(&mut c, &mut mem, false, 65535, 0);
        assert_eq!(c, [0., 1., 0., 0.4]);
    }
}

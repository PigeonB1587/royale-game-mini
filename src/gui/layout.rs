use super::design::*;
use macroquad::prelude::*;
use std::cell::RefCell;

struct Frame {
    target: RenderTarget,
    present: Material,
    width: u32,
    height: u32,
    active: bool,
}

thread_local! {
    static FRAME: RefCell<Option<Frame>> = const { RefCell::new(None) };
}

pub(crate) fn dimensions(w: f32, h: f32) -> (f32, f32, f32) {
    // MIN is the design canvas, not a constraint on native window bounds.
    let (w, h) = (w.max(1.), h.max(1.));
    let scale = (w / MIN.x).min(h / MIN.y);
    (w / scale, h / scale, scale)
}
pub(crate) fn size() -> Vec2 {
    let (w, h, _) = dimensions(screen_width(), screen_height());
    vec2(w, h)
}
pub(super) fn mouse() -> Vec2 {
    Vec2::from(mouse_position()) / dimensions(screen_width(), screen_height()).2
}
fn active_target() -> Option<RenderTarget> {
    FRAME.with(|frame| {
        frame
            .borrow()
            .as_ref()
            .filter(|frame| frame.active)
            .map(|frame| frame.target.clone())
    })
}
fn logical_camera(target: Option<RenderTarget>) {
    let s = size();
    // FBO textures are composed with a vertical flip, matching miniquad's
    // offscreen convention where positive logical Y maps down on screen.
    let y = if target.is_some() {
        -2. / s.y
    } else {
        2. / s.y
    };
    set_camera(&Camera2D {
        target: s * 0.5,
        zoom: vec2(2. / s.x, y),
        render_target: target,
        ..Default::default()
    });
}
/// Start a GUI frame in an off-screen target that the renderer can sample for
/// backdrop blur without relying on default-framebuffer texture copies.
pub(crate) fn begin_frame() {
    let (width, height) = miniquad::window::screen_size();
    let (width, height) = (width.round().max(1.) as u32, height.round().max(1.) as u32);
    FRAME.with(|frame| {
        let mut frame = frame.borrow_mut();
        let recreate = frame
            .as_ref()
            .is_none_or(|frame| frame.width != width || frame.height != height);
        if recreate {
            let target = render_target(width, height);
            target.texture.set_filter(FilterMode::Linear);
            let present = load_material(
                ShaderSource::Glsl {
                    vertex: PRESENT_VERT,
                    fragment: PRESENT_FRAG,
                },
                MaterialParams::default(),
            )
            .expect("presentation material");
            *frame = Some(Frame {
                target,
                present,
                width,
                height,
                active: true,
            });
        } else if let Some(frame) = frame.as_mut() {
            frame.active = true;
        }
    });
    screen_camera();
}
/// Compose the completed off-screen frame onto the default framebuffer.
pub(crate) fn present_frame() {
    let (target, present) = FRAME
        .with(|frame| {
            let mut frame = frame.borrow_mut();
            let target = frame
                .as_ref()
                .filter(|frame| frame.active)
                .map(|frame| (frame.target.clone(), frame.present.clone()));
            if let Some(frame) = frame.as_mut() {
                frame.active = false;
            }
            target
        })
        .unzip();
    let (Some(target), Some(present)) = (target, present) else {
        return;
    };
    set_default_camera();
    gl_use_material(&present);
    draw_texture_ex(
        &target.texture,
        0.,
        0.,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(screen_width(), screen_height())),
            flip_y: true,
            ..Default::default()
        },
    );
    gl_use_default_material();
}
pub(crate) fn frame_target() -> Option<RenderTarget> {
    active_target()
}
pub(crate) fn snapshot_camera(target: &RenderTarget) {
    logical_camera(Some(target.clone()));
}
pub(crate) fn screen_camera() {
    if let Some(target) = active_target() {
        let (width, height) = (screen_width().max(1.), screen_height().max(1.));
        set_camera(&Camera2D {
            target: vec2(width, height) * 0.5,
            zoom: vec2(2. / width, -2. / height),
            render_target: Some(target),
            ..Default::default()
        });
    } else {
        set_default_camera();
    }
}
pub(crate) fn begin() {
    logical_camera(active_target());
}
pub(super) fn center(s: Vec2, w: f32, h: f32) -> Rect {
    Rect::new((s.x - w) * 0.5, (s.y - h) * 0.5, w, h)
}
pub(super) fn fit(s: Vec2, ratio: f32) -> Rect {
    let h = s.y.min(s.x / ratio);
    center(s, h * ratio, h)
}
pub(super) fn inset(r: Rect, d: f32) -> Rect {
    Rect::new(r.x + d, r.y + d, r.w - 2. * d, r.h - 2. * d)
}
pub(crate) fn regions(s: Vec2) -> (Rect, Rect) {
    // A narrower overlay leaves the camera-framed stage visible on tablets.
    let wide = ((s.x / s.y - 1.15) / (16. / 9. - 1.15)).clamp(0., 1.);
    let split = s.x * (0.59 + 0.095 * wide);
    (
        Rect::new(split, 140., s.x - split - EDGE, s.y - 204.),
        Rect::new(278., 154., split - 308., s.y - 234.),
    )
}
pub(crate) const ITEM_INFO_TOP: f32 = 84.;
pub(crate) const ITEM_INFO_MAX_HEIGHT: f32 = 148.;

/// Both rooms occupy fixed adjacent panels in stage coordinates. Only the
/// camera center changes during a room switch; zoom depends on the window alone.
#[derive(Clone, Copy)]
pub(crate) struct PreviewCamera {
    screen: Vec2,
    center: Vec2,
    zoom: f32,
}
pub(crate) const PREVIEW_STAGE: Vec2 = MIN;
// MainScene's Y = -2.64 in the ten-unit orthographic stage. X is adapted
// once for the Rust room artwork/overlay composition, not to the live pose.
pub(crate) const PREVIEW_ROOT: Vec2 = Vec2::new(1054., MIN.y * (0.5 + 2.64 / 10.));

impl PreviewCamera {
    pub fn new(screen: Vec2, lab: f32) -> Self {
        let screen = screen.max(Vec2::ONE);
        let zoom = (screen / PREVIEW_STAGE).max_element();
        let half_width = (screen.x / zoom * 0.5).min(MIN.x * 0.5);
        // Reframe by moving the camera across the artwork, not its contents.
        let x = (PREVIEW_ROOT.x - half_width * 0.56).clamp(half_width, MIN.x - half_width);
        Self {
            screen,
            center: vec2(x + MIN.x * lab, MIN.y * 0.5),
            zoom,
        }
    }
    pub fn project(self, point: Vec2) -> Vec2 {
        (point - self.center) * self.zoom + self.screen * 0.5
    }
    pub fn screen(self) -> Vec2 {
        self.screen
    }
    pub fn view(self) -> glam::Mat4 {
        let half = self.screen / (2. * self.zoom);
        glam::Mat4::orthographic_rh_gl(-half.x, half.x, -half.y, half.y, -1., 1.)
            * glam::Mat4::from_translation(glam::Vec3::new(-self.center.x, self.center.y, 0.))
    }
    pub fn room(self, lab: bool) -> Rect {
        let pos = self.project(vec2(if lab { MIN.x } else { 0. }, 0.));
        Rect::new(pos.x, pos.y, MIN.x * self.zoom, MIN.y * self.zoom)
    }
    pub fn visible_room(self, lab: bool) -> Option<Rect> {
        self.room(lab)
            .intersect(Rect::new(0., 0., self.screen.x, self.screen.y))
            .filter(|r| r.w > 0. && r.h > 0.)
    }
    pub fn zoom(self) -> f32 {
        self.zoom
    }
}

const PRESENT_VERT: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
uniform mat4 Model, Projection;
varying mediump vec2 uv;
void main(){gl_Position=Projection*Model*vec4(position,1.);uv=texcoord;}
"#;
const PRESENT_FRAG: &str = r#"#version 100
precision mediump float;
uniform sampler2D Texture;
varying mediump vec2 uv;
void main(){gl_FragColor=vec4(texture2D(Texture,uv).rgb,1.);}
"#;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn room_camera_fills_the_window_by_cropping_the_design_stage() {
        for (screen, room) in [
            (vec2(1280., 720.), Rect::new(0., 0., 1280., 720.)),
            (vec2(1600., 720.), Rect::new(0., -90., 1600., 900.)),
            (vec2(800., 720.), Rect::new(-430., 0., 1280., 720.)),
        ] {
            let viewport = Rect::new(0., 0., screen.x, screen.y);
            for lab in [false, true] {
                let camera = PreviewCamera::new(screen, if lab { 1. } else { 0. });
                assert_eq!(camera.room(lab), room);
                assert_eq!(camera.visible_room(lab), Some(viewport));
                assert_eq!(camera.visible_room(!lab), None);
            }
            let middle = PreviewCamera::new(screen, 0.5);
            let seam = middle.room(true).x.clamp(0., screen.x);
            let left = middle.visible_room(false).map_or(0., |r| r.w);
            let right = middle.visible_room(true).map_or(0., |r| r.w);
            assert!((left - seam).abs() < 0.001);
            assert!((left + right - screen.x).abs() < 0.001);
        }
    }
    #[test]
    fn room_camera_pans_the_same_fixed_stage_without_zooming() {
        for screen in [vec2(1280., 720.), vec2(1600., 720.), vec2(600., 900.)] {
            let dressing = PreviewCamera::new(screen, 0.);
            let middle = PreviewCamera::new(screen, 0.5);
            let lab = PreviewCamera::new(screen, 1.);
            assert_eq!(dressing.zoom(), middle.zoom());
            assert_eq!(dressing.zoom(), lab.zoom());
            assert!((dressing.room(false).point() - lab.room(true).point()).length() < 0.001);
            assert!((middle.room(false).right() - middle.room(true).x).abs() < 0.001);
            assert!(
                (middle.room(true).x - lab.room(true).x - MIN.x * lab.zoom() * 0.5).abs() < 0.001
            );
            let point = vec2(MIN.x * 1.6, MIN.y * 0.8);
            let pixels = middle.project(point);
            let ndc = middle
                .view()
                .transform_point3(glam::Vec3::new(point.x, -point.y, 0.));
            assert!((pixels - vec2(ndc.x + 1., 1. - ndc.y) * screen * 0.5).length() < 0.001);
        }
    }
    #[test]
    fn landscape_fit_never_crops_even_portrait_exports() {
        for (w, h) in [
            (1280., 720.),
            (3440., 1440.),
            (1920., 1200.),
            (2560., 1440.),
            (800., 600.),
            (600., 900.),
        ] {
            let (x, y, k) = dimensions(w, h);
            let s = vec2(x, y);
            assert!((s * k - vec2(w, h)).length() < 0.001);
            let (a, b) = regions(s);
            assert!(!a.overlaps(&b));
            for ratio in [16. / 9., 1., 9. / 16.] {
                let r = fit(s, ratio);
                assert!(r.x >= -0.001 && r.y >= -0.001);
                assert!((r.w / r.h - ratio).abs() < 0.001);
            }
        }
    }
}

//! Native macroquad display-list renderer. Only mask fragments sample their backdrop.
use super::{
    design::*,
    frame::{Frame, Hit, Paint},
    icons, layout,
    textures::Cache,
};
use macroquad::{
    miniquad::{BlendFactor, BlendState, BlendValue, Equation},
    prelude::*,
};

pub(crate) struct Renderer {
    masks: [Texture2D; 7],
    blur: Material,
    clip: Material,
    low_performance: bool,
    pub(super) cache: Cache,
}

#[derive(Clone, Copy)]
struct Clip {
    bounds: Vec4,
    fade: Vec4,
}
impl Clip {
    fn new(r: Rect, fade: Vec4) -> Self {
        Self {
            bounds: vec4(r.x, r.y, r.right(), r.bottom()),
            fade,
        }
    }

    fn apply(self, material: &Material) {
        material.set_uniform("Bounds", self.bounds);
        material.set_uniform("Fade", self.fade);
    }
}

// Use the very same nine-sliced mask as the card, with an inset stroke.
fn card_outline(image: &mut Image) {
    let source = image.bytes.clone();
    let (w, h) = (i32::from(image.width), i32::from(image.height));
    let alpha = |x, y| {
        if (0..w).contains(&x) && (0..h).contains(&y) {
            source[(y * w + x) as usize * 4 + 3]
        } else {
            0
        }
    };
    for y in 0..h {
        for x in 0..w {
            let outer = alpha(x, y);
            let inner = [
                (-24, 0),
                (24, 0),
                (0, -24),
                (0, 24),
                (-17, -17),
                (17, -17),
                (-17, 17),
                (17, 17),
            ]
            .into_iter()
            .map(|(dx, dy)| alpha(x + dx, y + dy))
            .min()
            .unwrap();
            image.bytes[(y * w + x) as usize * 4 + 3] = outer.saturating_sub(inner);
        }
    }
}

impl Renderer {
    pub(super) fn wardrobe(&self, camera: layout::PreviewCamera) {
        for (key, lab) in [
            ("assets/ui/studio/UndergroundBGLab.png", true),
            ("assets/ui/studio/UndergroundBGCustomize.png", false),
        ] {
            let room = camera.room(lab);
            let Some(visible) = camera.visible_room(lab) else {
                continue;
            };
            if let Some(tex) = self.cache.get(key) {
                let sx = tex.width() / room.w;
                let sy = tex.height() / room.h;
                draw_texture_ex(
                    tex,
                    visible.x,
                    visible.y,
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(visible.size()),
                        source: Some(Rect::new(
                            (visible.x - room.x) * sx,
                            (visible.y - room.y) * sy,
                            visible.w * sx,
                            visible.h * sy,
                        )),
                        ..Default::default()
                    },
                );
            }
        }
    }
    pub(crate) fn new() -> Result<Self, String> {
        let mask = |shape: Shape| -> Result<Texture2D, String> {
            let mut image =
                crate::assets::decode_png(format!("assets/ui/{}.png", shape.slice().0))?;
            icons::whiten(&mut image.bytes);
            if shape == Shape::CardOutline {
                card_outline(&mut image);
            }
            Ok(Texture2D::from_image(&image))
        };
        let material = |fragment, uniforms| {
            load_material(
                ShaderSource::Glsl {
                    vertex: VERT,
                    fragment,
                },
                MaterialParams {
                    uniforms,
                    pipeline_params: PipelineParams {
                        color_blend: Some(BlendState::new(
                            Equation::Add,
                            BlendFactor::Value(BlendValue::SourceAlpha),
                            BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
                        )),
                        ..Default::default()
                    },
                    ..Default::default()
                },
            )
            .map_err(|e| e.to_string())
        };
        let blur = material(
            FRAG,
            vec![
                UniformDesc::new("Step", UniformType::Float2),
                UniformDesc::new("Bounds", UniformType::Float4),
                UniformDesc::new("Fade", UniformType::Float4),
            ],
        )?;
        let clip = material(
            CLIP,
            vec![
                UniformDesc::new("Bounds", UniformType::Float4),
                UniformDesc::new("Fade", UniformType::Float4),
                UniformDesc::new("Rounded", UniformType::Float3),
            ],
        )?;
        Ok(Self {
            masks: [
                mask(Shape::Panel)?,
                mask(Shape::Button)?,
                mask(Shape::Outline)?,
                mask(Shape::ItemOutline)?,
                mask(Shape::BreedOutline)?,
                mask(Shape::CardOutline)?,
                mask(Shape::SceneOutline)?,
            ],
            blur,
            clip,
            low_performance: false,
            cache: Cache::new().map_err(|e| e.to_string())?,
        })
    }
    pub(crate) fn opening(&self, r: Rect) {
        self.shape(r, Shape::Panel, Palette::new().panel, None);
    }
    pub(crate) fn set_low_performance(&mut self, enabled: bool) {
        self.low_performance = enabled;
    }
    fn shape(&self, r: Rect, s: Shape, c: Color, clip: Option<Clip>) {
        if c.a <= 0. {
            return;
        }
        if r.w <= 0. || r.h <= 0. {
            return;
        }
        let mask = match s {
            Shape::Card | Shape::CardFill | Shape::Settings => Shape::Panel,
            _ => s,
        };
        let tex = &self.masks[mask as usize];
        // The breed outline matches the entire original card, including its footer.
        if s == Shape::BreedOutline {
            draw_texture_ex(
                tex,
                r.x,
                r.y,
                c,
                DrawTextureParams {
                    dest_size: Some(r.size()),
                    ..Default::default()
                },
            );
            return;
        }
        let (_, border, corner) = s.slice();
        let k = corner.min(r.w * 0.5).min(r.h * 0.5);
        let x = [r.x, r.x + k, r.right() - k, r.right()];
        let y = [r.y, r.y + k, r.bottom() - k, r.bottom()];
        let u = [0., border, tex.width() - border, tex.width()];
        let v = [0., border, tex.height() - border, tex.height()];
        let blur = s
            .blur_radius()
            .filter(|_| c.a < 1. && !self.low_performance);
        if let Some(radius) = blur {
            let size = layout::size();
            self.blur
                .set_uniform("Step", vec2(radius / size.x, radius / size.y));
            clip.unwrap_or_else(|| Clip::new(Rect::new(0., 0., size.x, size.y), Vec4::ZERO))
                .apply(&self.blur);
            gl_use_material(&self.blur);
        }
        for j in 0..3 {
            for i in 0..3 {
                let src = Rect::new(u[i], v[j], u[i + 1] - u[i], v[j + 1] - v[j]);
                draw_texture_ex(
                    tex,
                    x[i],
                    y[j],
                    c,
                    DrawTextureParams {
                        dest_size: Some(vec2(x[i + 1] - x[i], y[j + 1] - y[j])),
                        source: Some(src),
                        ..Default::default()
                    },
                );
            }
        }
        if blur.is_some() {
            if clip.is_some() {
                gl_use_material(&self.clip);
            } else {
                gl_use_default_material();
            }
        }
    }
    pub(super) fn draw(&self, f: &Frame, fonts: [&Font; 4], focus: Option<&Hit>) {
        layout::begin();
        let mut clip = None;
        let tile_focus = focus.and_then(|hit| hit.outline);
        for (index, &(r, ref p)) in f.paint.iter().enumerate() {
            match p {
                Paint::Clip(horizontal, start, end) => {
                    self.clip.set_uniform("Rounded", Vec3::ZERO);
                    let list = Clip::new(
                        r,
                        if *horizontal {
                            vec4(*start, 0., *end, 0.)
                        } else {
                            vec4(0., *start, 0., *end)
                        },
                    );
                    list.apply(&self.clip);
                    clip = Some(list);
                    gl_use_material(&self.clip);
                }
                Paint::EndClip => {
                    clip = None;
                    gl_use_default_material()
                }
                Paint::Shape(s, c) => self.shape(
                    r,
                    *s,
                    if tile_focus == Some(index) { WHITE } else { *c },
                    clip,
                ),
                Paint::Text(t, size, c, left, bold) => {
                    let font = fonts[usize::from(!t.is_ascii()) * 2 + usize::from(*bold)];
                    text_at(font, r, t, *size, *c, *left);
                }
                Paint::Solid(c) => draw_rectangle(r.x, r.y, r.w, r.h, *c),
                Paint::Image(key, c, rotation, radius, placeholder, left) => {
                    if let Some(tex) = self.cache.get(key) {
                        let scale = (r.w / tex.width()).min(r.h / tex.height());
                        let size = vec2(tex.width(), tex.height()) * scale;
                        let mut origin = r.center() - size * 0.5;
                        if *left {
                            origin.x = r.x;
                        }
                        if *radius > 0. {
                            if clip.is_none() {
                                Clip::new(r, Vec4::ZERO).apply(&self.clip);
                                gl_use_material(&self.clip);
                            }
                            self.clip.set_uniform(
                                "Rounded",
                                size.extend(radius.min(size.min_element() * 0.5)),
                            );
                        }
                        draw_texture_ex(
                            tex,
                            origin.x,
                            origin.y,
                            *c,
                            DrawTextureParams {
                                dest_size: Some(size),
                                rotation: *rotation,
                                ..Default::default()
                            },
                        );
                        if *radius > 0. {
                            self.clip.set_uniform("Rounded", Vec3::ZERO);
                            if clip.is_none() {
                                gl_use_default_material();
                            }
                        }
                    } else if let Some(fill) = placeholder {
                        self.shape(
                            r,
                            Shape::Button,
                            Color {
                                a: c.a * fill.a,
                                ..*fill
                            },
                            clip,
                        );
                    }
                }
            }
        }
        if let Some(hit) = focus.filter(|_| tile_focus.is_none()) {
            let shape = Shape::Outline;
            self.shape(shape.outline_rect(hit.rect), shape, WHITE, None);
        }
    }
}
pub(crate) fn label(font: &Font, r: Rect, text: &str, size: u16, c: Color) {
    text_at(font, r, text, size, c, false);
}
fn text_at(font: &Font, r: Rect, text: &str, size: u16, c: Color, left: bool) {
    let mut name: String = text.chars().take(100).collect();
    // Give longer translations a little room before resorting to an ellipsis.
    let mut size = size;
    while size > 12 && measure_text(&name, Some(font), size, 1.).width > r.w - GAP {
        size -= 1;
    }
    let mut clipped = name.len() < text.len();
    while !name.is_empty()
        && measure_text(&name, Some(font), size, 1.).width
            > r.w - GAP - if clipped { size as f32 } else { 0. }
    {
        name.pop();
        clipped = true;
    }
    if clipped {
        name.push('…');
    }
    if name.is_empty() {
        return;
    }
    let d = measure_text(&name, Some(font), size, 1.);
    draw_text_ex(
        &name,
        if left {
            r.x
        } else {
            r.center().x - d.width * 0.5
        },
        r.center().y - d.height * 0.5 + d.offset_y,
        TextParams {
            font: Some(font),
            font_size: size,
            color: c,
            ..Default::default()
        },
    );
}
const VERT: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
uniform mat4 Model, Projection;
varying mediump vec2 uv, pos, logical;
varying lowp vec4 tint;
void main(){logical=position.xy;gl_Position=Projection*Model*vec4(position,1.);pos=gl_Position.xy*.5+.5;uv=texcoord;tint=color0/255.;}
"#;
const FRAG: &str = r#"#version 100
precision mediump float;
uniform sampler2D Texture, _ScreenTexture;
uniform vec2 Step;
uniform vec4 Bounds, Fade;
varying mediump vec2 uv, pos, logical;
varying lowp vec4 tint;
void main(){
 float a=texture2D(Texture,uv).a;
  vec4 d=vec4(logical-Bounds.xy,Bounds.zw-logical);
  if(a==0. || any(lessThan(d,vec4(0.)))) discard;
  vec4 m=smoothstep(vec4(0.),max(Fade,vec4(.01)),d);
 vec3 sum=vec3(0.);
  for(int y=-2;y<=2;y++)for(int x=-2;x<=2;x++)sum+=texture2D(_ScreenTexture,pos+Step*vec2(float(x),float(y))).rgb;
  gl_FragColor=vec4(mix(sum/25.,tint.rgb,tint.a*tint.a),a*min(tint.a*1.5,1.)*m.x*m.y*m.z*m.w);
}
"#;

const CLIP: &str = r#"#version 100
precision mediump float;
uniform sampler2D Texture;
uniform vec4 Bounds, Fade;
uniform vec3 Rounded;
varying mediump vec2 uv, logical;
varying lowp vec4 tint;
void main(){
 vec4 d=vec4(logical-Bounds.xy,Bounds.zw-logical);
 if(any(lessThan(d,vec4(0.)))) discard;
 vec4 m=smoothstep(vec4(0.),max(Fade,vec4(.01)),d);
 if(Rounded.z>0.) {
   vec2 q=Rounded.z-min(uv,1.-uv)*Rounded.xy;
   m.x*=1.-smoothstep(Rounded.z-.5,Rounded.z+.5,length(max(q,vec2(0.))));
 }
 gl_FragColor=texture2D(Texture,uv)*tint*vec4(1.,1.,1.,m.x*m.y*m.z*m.w);
}
"#;

use macroquad::prelude::*;

pub(super) const MIN: Vec2 = Vec2::new(1280., 720.);
pub(super) const GAP: f32 = 8.;
pub(super) const PAD: f32 = 12.;
pub(super) const ROW: f32 = 34.;
pub(super) const SMALL: u16 = 14;
pub(super) const BODY: u16 = 16;
pub(super) const TITLE: u16 = 21;
pub(super) const HERO: u16 = 34;
pub(super) const EDGE: f32 = 32.;

pub(super) const UNIT: f32 = 2. / 3.;

pub(super) const SELECTION: Color = color_u8!(84, 119, 139, 255);
pub(super) const ON_SELECTION: Color = WHITE;
pub(super) const MINT: Color = color_u8!(57, 158, 112, 255);
pub(super) const FLAME: Color = color_u8!(242, 113, 48, 255);
pub(super) const INK: Color = color_u8!(27, 30, 29, 255);
pub(super) const DIM: Color = color_u8!(14, 18, 17, 150);
pub(super) const GLASS: Color = color_u8!(37, 38, 42, 202);
pub(super) const CONTROL: Color = color_u8!(19, 21, 24, 207);
pub(super) const CLOSED: f32 = 0.26;
pub(super) const OUTLINE_MARGIN: f32 = 4.;

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub panel: Color,
    pub control: Color,
    pub text: Color,
    pub muted: Color,
}
impl Palette {
    pub fn new() -> Self {
        Self {
            panel: GLASS,
            control: CONTROL,
            text: WHITE,
            muted: color_u8!(183, 201, 192, 255),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Shape {
    Panel,
    Button,
    Outline,
    ItemOutline,
    BreedOutline,
    CardOutline,
    SceneOutline,
    Card,
    Settings,
    CardFill,
}
impl Shape {
    // Source borders from Sprite/*.asset. RoundedBackground is 400 PPU, booth art 100.
    pub fn slice(self) -> (&'static str, f32, f32) {
        match self {
            Self::Panel | Self::Settings => ("lobby/RoundedBackground", 160., 160. / 4. * UNIT),

            Self::Button => ("lobby/RoundedBackground", 160., 48.),
            Self::ItemOutline => ("studio/BigButtonOutline", 64., 19.),
            Self::BreedOutline => ("studio/BreedsBGOutline", 48., 23.),
            Self::SceneOutline => ("studio/SceneCardOutline", 84., 12. + OUTLINE_MARGIN),
            Self::Outline => ("studio/RoundedBorderSmaller", 62., 26.),
            Self::Card | Self::CardFill | Self::CardOutline => {
                ("lobby/RoundedBackground", 160., 17.)
            }
        }
    }

    pub fn outline_rect(self, card: Rect) -> Rect {
        match self {
            // These outlines share the exact outer contour of their backing.
            Self::CardOutline | Self::BreedOutline => card,
            _ => super::layout::inset(card, -OUTLINE_MARGIN),
        }
    }

    pub fn blur_radius(self) -> Option<f32> {
        match self {
            Self::Settings => Some(4.),
            Self::Panel | Self::Card => Some(3.),
            _ => None,
        }
    }
}

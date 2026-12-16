use super::*;
use crate::i18n::{Key, tr};
use std::collections::HashSet;

impl Style {
    pub fn in_detail(&self) -> bool {
        self.detail.is_some()
    }
    pub fn lab_motion(&self) -> Option<(Vec2, f32)> {
        if self.transition <= 0. {
            return None;
        }
        let t = (self.transition / CLOSED).powi(3);
        Some((
            vec2(if self.in_detail() { 42. } else { -42. } * t, 0.),
            1. - t,
        ))
    }
    pub(super) fn enter_detail(&mut self, root: usize, o: &mut Offsets) -> Result<(), String> {
        let w = self.mannequin.wardrobe();
        if self.tab != 0
            || self.in_detail()
            || root >= w.characters.len()
            || w.characters[root].parent_char.is_some()
        {
            return Ok(());
        }
        let id = &w.characters[root].inventory_id;
        let (all, _, _) = catalog::filter(w, 0, "");
        self.breeds = all
            .into_iter()
            .filter(|&i| i == root || w.characters[i].parent_char.as_ref() == Some(id))
            .collect();
        let preview = if self.search.trim().is_empty() || self.items.contains(&root) {
            if self.breeds.contains(&self.current) {
                self.current
            } else {
                root
            }
        } else {
            self.breeds
                .iter()
                .copied()
                .find(|i| self.items.contains(i))
                .unwrap_or(root)
        };
        let pos = self.breeds.iter().position(|&i| i == preview).unwrap_or(0);
        o.set(List::Breeds, pos.saturating_sub(2) * 132);
        self.detail = Some(root);
        self.transition = CLOSED;
        self.preview_breed(preview)
    }
    fn preview_breed(&mut self, i: usize) -> Result<(), String> {
        if self.lab_animal.wardrobe().current_character != i {
            self.lab_animal.choose(None, i);
            self.textures = PreviewTextures::start([&mut self.mannequin, &mut self.lab_animal])?;
        }
        Ok(())
    }
    pub fn leave_detail(&mut self) -> Result<(), String> {
        self.detail = None;
        self.breeds.clear();
        self.transition = CLOSED;
        self.preview_breed(self.current)
    }
    pub(super) fn overview(&self, f: &mut Frame, o: &Offsets, mut r: Rect) {
        let w = self.mannequin.wardrobe();
        let family = |i: usize| {
            let c = &w.characters[i];
            c.parent_char.as_ref().unwrap_or(&c.inventory_id)
        };
        let matching: HashSet<_> = self.items.iter().map(|&i| family(i)).collect();
        let roots: Vec<_> = w
            .characters
            .iter()
            .enumerate()
            .filter(|(_, c)| c.parent_char.is_none() && matching.contains(&c.inventory_id))
            .collect();
        if roots.is_empty() {
            f.title(r, tr(Key::NoMatchingAnimals));
            return;
        }
        r.x += 24.;
        r.w -= 48.;
        let rows = (r.h / 120.).floor().clamp(4., 8.) as usize;
        let height = r.h / rows as f32;
        let pitch = (height * 1.32).min(194.);
        let window = f.list(List::Animals, r, roots.len(), pitch, rows, o);
        for (j, &(index, c)) in roots
            .iter()
            .skip(window.first)
            .take(window.count)
            .enumerate()
        {
            let tile = layout::inset(
                Rect::new(
                    r.x + (j / rows) as f32 * pitch - window.shift,
                    r.y + (j % rows) as f32 * height,
                    pitch,
                    height,
                ),
                5.,
            );
            let active = family(self.current) == &c.inventory_id;
            f.shape(
                tile,
                Shape::Card,
                if active {
                    SELECTION
                } else {
                    color_u8!(28, 29, 33, 248)
                },
            );
            f.left(
                Rect::new(tile.x + 11., tile.y + 5., tile.w - 22., 24.),
                self.name(index),
                BODY,
                WHITE,
            );
            let face = Rect::new(tile.x + 6., tile.y + 29., tile.w - 12., tile.h - 35.);
            f.art(
                face,
                "assets/ui/studio/ResearchLabBubbles.png",
                color_u8!(89, 194, 217, 56),
                0.,
            );
            f.image(
                face,
                format!("@{}", c.head_icon.as_ref().unwrap_or(&c.icon)),
            );
            f.tile_hit(tile, Msg::Species(index), Shape::SpeciesOutline);
        }
        let progress = window.progress;
        f.end_list(window);
        pager(f, r, roots.len().div_ceil(rows) as f32 * pitch, progress);
    }
    pub(super) fn detail_view(&self, f: &mut Frame, o: &Offsets, root: usize) {
        let width = layout::regions(f.size).0.x - 106.;
        f.left(
            Rect::new(54., 28., width, 48.),
            self.name(root),
            HERO,
            WHITE,
        );
        f.left(
            Rect::new(55., 76., width, 26.),
            tr(Key::SelectASuperBreed),
            BODY,
            f.palette.muted,
        );
        f.button(
            Rect::new(f.size.x - 164., f.size.y - 68., 126., 42.),
            tr(Key::EscBack),
            Msg::Back,
            Tone::Plain,
        );
        // The 180x220 backing and 180x52 footer share the same scale.
        const SCALE: f32 = 120. / 180.;
        const CARD_H: f32 = 220. * SCALE;
        const FOOT_H: f32 = 52. * SCALE;
        let r = Rect::new(74., f.size.y * 0.81 - CARD_H - 10., width, CARD_H + 10.);
        let window = f.list(List::Breeds, r, self.breeds.len(), 132., 1, o);
        let w = self.mannequin.wardrobe();
        for (j, &index) in self
            .breeds
            .iter()
            .skip(window.first)
            .take(window.count)
            .enumerate()
        {
            let tile = Rect::new(
                r.x + 6. + j as f32 * 132. - window.shift,
                r.y + 5.,
                120.,
                CARD_H,
            );
            let c = &w.characters[index];
            let rarity = rarity::lookup(&c.inventory_id);
            let footer = Rect::new(tile.x, tile.bottom() - FOOT_H, tile.w, FOOT_H);
            // The original footer overlaps the bottom of a full-width square.
            let side = footer.y - tile.y;
            let image = Rect::new(tile.center().x - side * 0.5, tile.y, side, side);
            f.tile_backing(
                tile,
                "assets/ui/studio/BreedsBG.png",
                rarity.color(),
                rarity.color(),
            );
            if let Some(pattern) = rarity.premium_pattern() {
                f.thumbnail(image, format!("assets/{pattern}"), 15.);
            }
            f.thumbnail(image, format!("@{}", c.icon), 15.);
            f.image(footer, "assets/ui/studio/BreedsBGBottom.png");
            f.label(
                Rect {
                    x: footer.x + 5.,
                    w: footer.w - 10.,
                    ..footer
                },
                self.name(index),
                BODY,
                WHITE,
            );
            if self.current == index {
                f.image(
                    Rect::new(tile.right() - 30., footer.y - 30., 26., 26.),
                    view::CHECKMARK,
                );
            }
            f.tile_hit(tile, Msg::Item(index), Shape::BreedOutline);
        }
        let progress = window.progress;
        f.end_list(window);
        pager(f, r, self.breeds.len() as f32 * 132., progress);
        let start = f.paint.len();
        self.breed_info(f, self.lab_animal.wardrobe().current_character);
        f.item_info = Some(start..f.paint.len());
        f.inventory = Some((0, 0, f.paint.len()));
    }
    pub(super) fn breed_info(&self, f: &mut Frame, index: usize) {
        let y = f.size.y * 0.29;
        let (label, color) =
            rarity::lookup(catalog::entry(self.mannequin.wardrobe(), 0, index).1).badge();
        let badge = Rect::new(55., y, 56., 26.);
        f.shape(badge, Shape::Button, color);
        f.shape(layout::inset(badge, 1.6), Shape::Button, INK);
        f.label(badge, label, BODY, color);
        f.image(
            Rect::new(125., y + 2., 22., 22.),
            "assets/icons/ui/customizeicons/icon_animal.png",
        );
        f.left(Rect::new(153., y, 100., 26.), tr(Key::Breed), BODY, WHITE);
        f.left(
            Rect::new(54., y + 30., f.size.x * 0.5, 50.),
            self.name(index),
            HERO,
            WHITE,
        );
    }
}
fn pager(f: &mut Frame, r: Rect, span: f32, progress: f32) {
    if span <= r.w {
        return;
    }
    for next in [false, true] {
        let x = if next { r.right() } else { r.x - 32. };
        let arrow = Rect::new(x, r.center().y - 16., 32., 32.);
        let enabled = if next { progress < 1. } else { progress > 0. };
        f.art(
            layout::inset(arrow, 4.),
            "assets/ui/studio/ResearchLabPaginatorArrow.png",
            Color {
                a: if enabled { 1. } else { 0.36 },
                ..WHITE
            },
            if next { 0. } else { std::f32::consts::PI },
        );
        if enabled {
            f.hit(arrow, Msg::LabPage(next));
        }
    }
    let pages = (span / r.w).ceil() as usize;
    for i in 0..pages {
        let active = i == (progress * (pages - 1) as f32).round() as usize;
        let dot = Rect::new(
            r.right() - 16. * (pages - i) as f32,
            r.bottom() + 18.,
            10.,
            10.,
        );
        f.shape(
            if active { dot } else { layout::inset(dot, 1.5) },
            Shape::Button,
            Color {
                a: if active { 1. } else { 0.36 },
                ..WHITE
            },
        );
    }
}

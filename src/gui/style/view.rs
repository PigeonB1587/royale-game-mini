use super::*;
use crate::equipment::CategoryKind;
use crate::i18n::{Key, tr};

fn base() -> [&'static str; 6] {
    [
        tr(Key::Animal),
        tr(Key::Neck),
        tr(Key::Clothes),
        tr(Key::Eyes),
        tr(Key::Hat),
        tr(Key::Face),
    ]
}
pub(super) const CHECKMARK: &str = "assets/ui/studio/NewMenuMilestonesDetailsCheckmark.png";
const NONE_ICON: &str = "@UI/InventoryIcons/inventory-none";
impl Style {
    pub(super) fn group(&self, i: usize) -> usize {
        match i {
            0 => 0,
            1..=5 => 1,
            _ => match self.mannequin.wardrobe().equipment_catalog.categories[i - 6].kind {
                CategoryKind::Weapon => 2,
                CategoryKind::Umbrella | CategoryKind::Pet => 3,
                CategoryKind::Emote => 5,
            },
        }
    }
    pub fn info(&self, f: &mut Frame, index: usize) {
        if self.detail.is_some() {
            self.breed_info(f, index);
            return;
        }
        let preview = layout::regions(f.size).0;
        let w = self.mannequin.wardrobe();
        let id = catalog::entry(w, self.tab, index).1;
        let (category, icon) = match self.tab {
            0..=5 => (
                base()[self.tab],
                Some(["animal", "neck", "body", "eyes", "head", "face"][self.tab]),
            ),
            i => match w.equipment_catalog.categories[i - 6].kind {
                CategoryKind::Pet => (tr(Key::Pet), Some("pets")),
                CategoryKind::Umbrella => (tr(Key::Umbrella), Some("umbrella")),
                CategoryKind::Weapon => (tr(Key::WeaponSkin), None),
                CategoryKind::Emote => (tr(Key::Emote), Some("emote")),
            },
        };
        let sub = w.display_description(id, rarity::description(id));
        let r = Rect::new(
            preview.x,
            layout::ITEM_INFO_TOP,
            preview.w,
            if sub.is_empty() {
                100.
            } else {
                layout::ITEM_INFO_MAX_HEIGHT
            },
        );
        f.shape(r, Shape::Panel, color_u8!(17, 16, 25, 202));
        let x = r.x + 24.;
        let y = r.y + 54.;
        f.left(
            Rect::new(x, r.y + 15., r.w - 48., 32.),
            self.name(index),
            TITLE,
            WHITE,
        );
        let mut cx = x;
        if !catalog::is_empty_cosmetic(self.tab, index) {
            let (name, color) = rarity::for_item(w, id).badge();
            // Leave room for translated rarity names without shrinking the text.
            let width = name
                .chars()
                .map(|c| if c.is_ascii() { 11. } else { 16. })
                .sum::<f32>();
            let badge = Rect::new(x, y, (width + 20.).max(54.), 26.);
            f.shape(badge, Shape::Button, color);
            f.shape(
                layout::inset(badge, 1.6),
                Shape::Button,
                color_u8!(24, 22, 33, 255),
            );
            f.label(badge, name, BODY, color);
            cx = badge.right() + PAD;
        }
        if let Some(icon) = icon {
            f.image(
                Rect::new(cx, y + 2., 22., 22.),
                format!("assets/icons/ui/customizeicons/icon_{icon}.png"),
            );
            cx += 28.;
        }
        f.left(
            Rect::new(cx, y, r.right() - 24. - cx, 26.),
            category,
            BODY,
            WHITE,
        );
        if !sub.is_empty() {
            f.left(Rect::new(x, r.y + 98., r.w - 48., 30.), sub, BODY, WHITE);
        }
    }
    pub fn view(&self, f: &mut Frame, o: &Offsets) {
        if let Some(root) = self.detail {
            self.detail_view(f, o, root);
            return;
        }
        let (preview, mut grid) = layout::regions(f.size);
        let lab = self.tab == 0;
        let count = 6 + self.mannequin.wardrobe().equipment_catalog.categories.len();
        let group = self.group(self.tab);
        for (i, title) in [tr(Key::Customize), tr(Key::ResearchLab)]
            .into_iter()
            .enumerate()
        {
            let active = lab == (i == 1);
            f.button(
                Rect::new(38. + i as f32 * 120., 30., 112., 44.),
                title,
                Msg::Room(i == 1),
                selected(active),
            );
        }
        f.button(
            Rect::new(38., f.size.y - 64., 176., 42.),
            tr(Key::EscPhotoBooth),
            Msg::Back,
            Tone::Accent,
        );
        f.button(
            Rect::new(preview.right() - 124., 30., 124., 42.),
            tr(Key::OutfitDetails),
            Msg::Dialog(Modal::Outfit),
            Tone::Plain,
        );
        let start = f.paint.len();
        if lab {
            grid.w += grid.x - 46.;
            grid.x = 46.;
        } else {
            let width = (grid.w / 3.).min(158.);
            for (i, name) in [tr(Key::Outfit), tr(Key::WeaponSkin), tr(Key::Other)]
                .into_iter()
                .enumerate()
            {
                let g = i + 1;
                if let Some(first) = (0..count).find(|&i| self.group(i) == g) {
                    f.button(
                        Rect::new(grid.x + i as f32 * width, 32., width - 6., 40.),
                        name,
                        Msg::Group(first),
                        selected(g == group),
                    );
                }
            }
            let categories = Rect::new(38., 94., 216., grid.bottom() - 94.);
            self.categories(f, o, categories);
        }
        let search = Rect::new(grid.x, 94., grid.w - 130., 42.);
        f.search(
            search,
            &self.search,
            if lab {
                tr(Key::AnimalSearchHint)
            } else {
                tr(Key::ItemSearchHint)
            },
            Prompt::Search,
        );
        f.button(
            Rect::new(grid.right() - 120., 94., 120., 42.),
            tr(Key::ClearOutfit),
            Msg::Clear,
            Tone::Plain,
        );
        if lab {
            self.overview(f, o, grid);
            f.inventory = Some((0, start, f.paint.len()));
            return;
        }
        // Let the room show through the gaps between rarity tiles.
        f.shape(
            layout::inset(grid, -GAP),
            Shape::Panel,
            color_u8!(18, 14, 12, 72),
        );
        self.grid(f, o, grid);
        f.label(
            Rect::new(grid.x, grid.bottom() + 12., grid.w, ROW),
            format!("{} / {}", self.items.len(), self.total),
            BODY,
            WHITE,
        );
        let info_start = f.paint.len();
        self.info(f, self.current);
        f.item_info = Some(info_start..f.paint.len());
        if self.textures.is_some() {
            f.label(preview, tr(Key::LoadingCharacter), TITLE, WHITE);
        }
        f.inventory = Some((self.tab, start, f.paint.len()));
    }
    pub fn summary(&self, f: &mut Frame) {
        let c = &self.mannequin;
        let w = c.wardrobe();
        let r = f.compact_dialog(474., 354.);
        f.title(row(r, 10.), c.name());
        f.label(
            row(r, 41.),
            format!(
                "{}    ·    {}   {} / {}",
                c.skin_name(),
                c.animation_name(),
                c.animation_index(),
                c.animation_count()
            ),
            BODY,
            f.palette.text,
        );
        for (i, category) in base()[1..].iter().enumerate() {
            let index = w.selected[i];
            let rect = row(r, 82. + i as f32 * 43.);
            let (icon, _) = catalog::entry(w, i + 1, index);
            if index != 0 {
                f.image(Rect::new(rect.x + 6., rect.y, 34., 34.), format!("@{icon}"));
            }
            let label = format!("{category}  {} / {}", index + 1, w.items[i].len());
            f.left(
                Rect {
                    x: rect.x + 52.,
                    w: 142.,
                    ..rect
                },
                label,
                SMALL,
                f.palette.muted,
            );
            f.left(
                Rect {
                    x: rect.x + 174.,
                    w: rect.w - 174.,
                    ..rect
                },
                w.item_name(i),
                BODY,
                f.palette.text,
            );
        }
        f.button(
            row(r, 302.),
            if self.tab == 0 {
                tr(Key::BackToLab)
            } else {
                tr(Key::BackToWardrobe)
            },
            Msg::Back,
            Tone::Primary,
        );
    }
    fn categories(&self, f: &mut Frame, o: &Offsets, r: Rect) {
        let w = self.mannequin.wardrobe();
        let cats = &w.equipment_catalog.categories;
        let tabs: Vec<_> = (1..base().len() + cats.len())
            .filter(|&i| self.group(i) == self.group(self.tab))
            .collect();
        const PITCH: f32 = 48.;
        let panel = Rect {
            h: r.h.min(24. + PITCH * tabs.len() as f32),
            ..r
        };
        f.shape(panel, Shape::Panel, color_u8!(124, 109, 99, 126));
        let r = layout::inset(panel, 12.);
        let window = f.list(List::Categories, r, tabs.len(), PITCH, 1, o);
        for (j, &i) in tabs
            .iter()
            .skip(window.first)
            .take(window.count)
            .enumerate()
        {
            let label = if let Some(v) = base().get(i) {
                *v
            } else {
                let cat = &cats[i - 6];
                match cat.kind {
                    CategoryKind::Pet => tr(Key::Pet),
                    CategoryKind::Emote => continue,
                    CategoryKind::Umbrella => tr(Key::Umbrella),
                    CategoryKind::Weapon if i == 6 => tr(Key::MeleeSkin),
                    CategoryKind::Weapon => cat
                        .entries
                        .first()
                        .map(|base| w.category_name(&base.id))
                        .unwrap_or(&cat.label),
                }
            };
            let cell = Rect::new(
                r.x,
                r.y + PITCH * (j as f32 + 0.5) - 20. - window.shift,
                r.w,
                40.,
            );
            let active = self.tab == i;
            f.shape(
                cell,
                Shape::Button,
                if active {
                    FLAME
                } else {
                    color_u8!(25, 26, 29, 255)
                },
            );
            f.left_bold(
                Rect::new(cell.x + 46., cell.y, cell.w - 58., cell.h),
                label,
                SMALL,
                if active {
                    WHITE
                } else {
                    color_u8!(225, 225, 222, 255)
                },
            );
            f.hit(cell, Msg::Category(i));
            let icon = if i < 6 {
                Some(["animal", "neck", "body", "eyes", "head", "face"][i])
            } else {
                match cats[i - 6].kind {
                    CategoryKind::Umbrella => Some("umbrella"),
                    CategoryKind::Pet => Some("pets"),
                    _ => None,
                }
            };
            let icon_rect = Rect::new(cell.x + 14., cell.center().y - 12., 24., 24.);
            let icon_color = if active {
                WHITE
            } else {
                color_u8!(225, 225, 222, 255)
            };
            if let Some(icon) = icon {
                f.art(
                    icon_rect,
                    format!("assets/icons/ui/customizeicons/icon_{icon}.png"),
                    icon_color,
                    0.,
                );
            } else {
                let index = w.equipment_catalog.selected(&w.equipment, i - 6);
                let (icon, _) = catalog::entry(w, i, index);
                f.art(icon_rect, format!("@{icon}"), icon_color, 0.);
            }
        }
        f.end_list(window);
    }
    pub(super) fn name(&self, index: usize) -> &str {
        let w = self.mannequin.wardrobe();
        if catalog::is_empty_cosmetic(self.tab, index) {
            w.none_name()
        } else {
            w.display_name(catalog::entry(w, self.tab, index).1)
        }
    }
    fn grid(&self, f: &mut Frame, o: &Offsets, r: Rect) {
        let w = self.mannequin.wardrobe();
        let pitch = (r.w / 6.).min(124.);
        let window = f.list(List::Items, r, self.items.len(), pitch, 6, o);
        if self.items.is_empty() {
            f.title(r, tr(Key::NoMatchingItems));
        }
        for (j, &index) in self
            .items
            .iter()
            .skip(window.first)
            .take(window.count)
            .enumerate()
        {
            let x = (j % 6) as f32 * r.w / 6. + (r.w / 6. - pitch) / 2.;
            let y = (j / 6) as f32 * pitch - window.shift;
            let tile = layout::inset(Rect::new(r.x + x, r.y + y, pitch, pitch), 8.);
            let (icon, id) = catalog::entry(w, self.tab, index);
            let (path, color) = rarity::for_item(w, id).background();
            f.tile_backing(
                tile,
                format!("assets/{path}"),
                color,
                if color == WHITE { CONTROL } else { color },
            );
            let icon = if catalog::is_empty_cosmetic(self.tab, index) {
                NONE_ICON.to_owned()
            } else {
                format!("@{icon}")
            };
            f.image(layout::inset(tile, 4.), icon);
            if match self.tab {
                0 => false,
                1..=5 => w.items[self.tab - 1][index].use_cosmetics_anim_track,
                _ => w.equipment_catalog.has_sparkle(self.tab - 6, index),
            } {
                f.image(
                    Rect::new(tile.x, tile.y, 24., 24.),
                    "assets/icons/ui/shopsparkle.png",
                );
            }
            if index == self.current {
                let size = (tile.w * 0.24).round();
                let inset = (tile.w * 0.035).round();
                f.image(
                    Rect::new(
                        tile.right() - size - inset,
                        tile.bottom() - size - inset,
                        size,
                        size,
                    ),
                    CHECKMARK,
                );
            }
            f.tile_hit(tile, Msg::Item(index), Shape::ItemOutline);
        }
        f.end_list(window);
    }
}

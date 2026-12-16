use crate::i18n::{Key, tr};
pub(super) mod tint;
use super::{design::*, frame::*, message::*};
use crate::{booth::Booth, wardrobe::Wardrobe};
use macroquad::prelude::*;

fn menu_row(panel: Rect, index: usize) -> Rect {
    row(panel, 58. + index as f32 * 43.)
}

pub(super) fn view(
    f: &mut Frame,
    b: &Booth,
    m: Modal,
    o: &Offsets,
    quitting: bool,
    memory: [f32; 2],
) {
    match m {
        Modal::Project => {
            let r = f.compact_dialog(346., 284.);
            f.title(
                row(r, 12.),
                b.project.as_ref().map_or(tr(Key::Project), |p| &p.name),
            );
            for (i, (name, msg)) in [
                (tr(Key::SaveProject), Msg::Save),
                (tr(Key::Rename), Msg::Prompt(Prompt::Rename)),
                (tr(Key::ExportProjectFile), Msg::Prompt(Prompt::Export)),
                (tr(Key::BackToProjects), Msg::Dialog(Modal::Leave)),
                (tr(Key::KeepEditing), Msg::Back),
            ]
            .into_iter()
            .enumerate()
            {
                f.button(
                    menu_row(r, i),
                    name,
                    msg,
                    if i == 4 { Tone::Primary } else { Tone::Plain },
                );
            }
        }
        Modal::Leave | Modal::Delete => {
            let delete = m == Modal::Delete;
            let r = if delete {
                f.dialog(456., 222.)
            } else {
                f.compact_dialog(308., 198.)
            };
            f.title(
                row(r, if delete { 20. } else { 12. }),
                if delete {
                    tr(Key::RemoveThisCharacter)
                } else if quitting {
                    tr(Key::SaveBeforeQuitting)
                } else {
                    tr(Key::SaveBeforeLeaving)
                },
            );
            f.button(
                if delete {
                    row(r, r.h - PAD - ROW)
                } else {
                    menu_row(r, 2)
                },
                tr(Key::Cancel),
                Msg::Back,
                Tone::Plain,
            );
            if delete {
                f.button(row(r, 112.), tr(Key::Remove), Msg::Delete, Tone::Accent);
            } else {
                f.button(
                    menu_row(r, 0),
                    tr(Key::SaveAndLeave),
                    Msg::SaveLeave,
                    Tone::Primary,
                );
                f.button(
                    menu_row(r, 1),
                    tr(Key::DiscardChanges),
                    Msg::Discard,
                    Tone::Accent,
                );
            }
        }
        Modal::Color => {
            if let Some(c) = b.selected() {
                tint::view(f, c.placement.color, memory);
            }
        }
        Modal::Equipment | Modal::Emote => {
            if let Some(c) = b.selected() {
                gear(f, c.wardrobe(), m == Modal::Emote, o);
            }
        }
        _ => {}
    }
}
fn gear(f: &mut Frame, w: &Wardrobe, emotes: bool, o: &Offsets) {
    if !emotes {
        equipment(f, w, o);
        return;
    }
    f.begin_modal();
    let r = super::layout::center(f.size, 842., 594.);
    f.panels.push(r);
    f.shape(r, Shape::Panel, color_u8!(23, 27, 32, 158));
    let catalog = &w.equipment_catalog;
    f.title(row(r, 16.), tr(Key::Emotes));
    f.button(
        Rect::new(r.right() - 135., r.y + 18., 108., ROW),
        tr(Key::EscBack),
        Msg::Back,
        Tone::Plain,
    );
    let area = Rect::new(r.x + 36., r.y + 74., r.w - 72., 498.);
    {
        let first = o.get(List::Gear) as usize;
        wheel(f, w, area.center(), first);
        let page = format!("{} / {}", first / 8 + 1, catalog.emotes.len().div_ceil(8));
        f.label(
            Rect::new(area.x, area.y, 110., ROW),
            page,
            BODY,
            f.palette.text,
        );
        for (i, dir) in [-1, 1].into_iter().enumerate() {
            let can = if i == 0 {
                first > 0
            } else {
                first + 8 < catalog.emotes.len()
            };
            f.button(
                Rect::new(
                    area.x + (area.w - 88.) * i as f32,
                    area.center().y - ROW / 2.,
                    88.,
                    ROW,
                ),
                if i == 0 {
                    tr(Key::Previous)
                } else {
                    tr(Key::Next)
                },
                Msg::Cycle(dir),
                if can { Tone::Plain } else { Tone::Disabled },
            );
        }
    }
}
fn equipment(f: &mut Frame, w: &Wardrobe, o: &Offsets) {
    // Keep the live canvas visible while swapping equipment.
    f.paint.clear();
    f.move_marker = None;
    f.begin_modal();
    f.paint.pop();
    let bounds = Rect::new(38., 30., 386., f.size.y - 60.);
    f.panel(bounds, Shape::Settings);
    f.left(
        Rect::new(bounds.x + 22., bounds.y + 16., 220., 40.),
        tr(Key::Equipment),
        TITLE,
        WHITE,
    );
    f.button(
        Rect::new(bounds.right() - 130., bounds.y + 18., 110., 36.),
        tr(Key::EmptyHands),
        Msg::UseConfigured,
        selected(w.equipment.weapon.is_none()),
    );
    let grid = Rect::new(
        bounds.x + 14.,
        bounds.y + 68.,
        bounds.w - 28.,
        bounds.h - 88.,
    );
    let gear = w.equipment_catalog.booth_weapons(&w.equipment);
    let window = f.list(List::Gear, grid, gear.len(), 68., 1, o);
    for (j, e) in gear
        .iter()
        .skip(window.first)
        .take(window.count)
        .enumerate()
    {
        let i = window.first + j;
        let tile = Rect::new(
            grid.x + 6.,
            grid.y + 5. + j as f32 * 68. - window.shift,
            grid.w - 12.,
            58.,
        );
        let active = w.equipment.weapon.as_ref() == Some(&e.id);
        f.shape(tile, Shape::Card, if active { SELECTION } else { CONTROL });
        f.image(
            Rect::new(tile.x + 10., tile.y + 2., 62., 54.),
            format!("@{}", e.icon),
        );
        f.left(
            Rect::new(tile.x + 84., tile.y, tile.w - 126., tile.h),
            w.display_name(&e.id),
            BODY,
            WHITE,
        );
        if active {
            f.image(
                Rect::new(tile.right() - 34., tile.y + 18., 22., 22.),
                "assets/ui/studio/NewMenuMilestonesDetailsCheckmark.png",
            );
        }
        f.tile_hit(tile, Msg::Gear(i), Shape::SceneOutline);
    }
    f.end_list(window);
    f.button(
        Rect::new(f.size.x - 172., f.size.y - 74., 134., 44.),
        tr(Key::EscBack),
        Msg::Back,
        Tone::Plain,
    );
}
fn wheel(f: &mut Frame, w: &Wardrobe, center: Vec2, first: usize) {
    use std::f32::consts::FRAC_PI_4;
    let scaled_rect = |p: Vec2, w: f32, h: f32| {
        Rect::new(
            p.x - w * WHEEL_SCALE / 2.,
            p.y - h * WHEEL_SCALE / 2.,
            w * WHEEL_SCALE,
            h * WHEEL_SCALE,
        )
    };
    let mut slices = Vec::with_capacity(8);
    for (i, e) in w
        .equipment_catalog
        .emotes
        .iter()
        .enumerate()
        .skip(first)
        .take(8)
    {
        let a = (i - first) as f32 * FRAC_PI_4;
        let axis = vec2(a.sin(), -a.cos());
        let pos = center + axis * (154. * WHEEL_SCALE);
        let r = scaled_rect(pos, 108., 100.);
        let bg = center + axis * (157. * WHEEL_SCALE);
        let tint = super::style::emote_color(&e.id);
        let shape = scaled_rect(bg, 146., 106.);
        let backing = f.paint.len();
        f.art(shape, "assets/ui/studio/EmoteWheelBackingMask.png", tint, a);
        let highlight = f.paint.len();
        f.art(
            super::layout::inset(shape, -OUTLINE_MARGIN),
            EMOTE_HOVER,
            Color { a: 0., ..WHITE },
            a,
        );
        slices.push(EmoteSlice {
            index: i,
            backing,
            highlight,
            name: w.display_name(&e.id).to_owned(),
        });
        f.image(super::layout::inset(r, 10.), format!("@{}", e.icon));
        f.wedge(r, center, i);
    }
    let caption = f.paint.len();
    f.label(
        Rect::new(center.x - 110., center.y - ROW * 0.5, 220., ROW),
        tr(Key::SelectEmote),
        TITLE,
        f.palette.text,
    );
    f.emote_wheel = Some(EmoteWheel { caption, slices });
}

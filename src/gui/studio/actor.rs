use super::*;
use crate::i18n::{Key, tr};
use crate::{
    character::Character,
    model::{Action, ReferenceFrame},
};

pub(super) fn view(
    f: &mut Frame,
    b: &Booth,
    area: Rect,
    section: Section,
    o: &Offsets,
    folds: &[Fold; 2],
) {
    if let Some(bounds) = folds[0].layout(f, area, false) {
        characters(f, b, bounds, o);
    }
    if let Some(c) = b.selected() {
        let inspector = Rect::new(f.size.x - area.x - 332., area.y, 332., area.h);
        if let Some(bounds) = folds[1].layout(f, inspector, true) {
            details(f, c, bounds, section, o);
        }
    }
}

fn characters(f: &mut Frame, b: &Booth, area: Rect, o: &Offsets) {
    let n = b.active_count();
    let bounds = Rect {
        h: 112. + n.clamp(1, 10) as f32 * 48.,
        ..area
    };
    let r = panel(f, bounds, &format!("{}   ·   {n}", tr(Key::Characters)));
    f.button(row(r, 56.), tr(Key::AddActor), Msg::Add, Tone::Plain);
    let list = Rect {
        h: bounds.h - 112.,
        ..row(r, 96.)
    };
    let window = f.list(List::Actors, list, n, 48., 1, o);
    for (j, c) in b
        .characters
        .iter()
        .take(n)
        .skip(window.first)
        .take(window.count)
        .enumerate()
    {
        let i = window.first + j;
        let cell = Rect::new(
            list.x,
            list.y + 4. + j as f32 * 48. - window.shift,
            list.w,
            40.,
        );
        f.shape(
            cell,
            Shape::Button,
            if b.selected == Some(i) {
                SELECTION
            } else {
                CONTROL
            },
        );
        let animal = &c.wardrobe().characters[c.wardrobe().current_character];
        f.thumbnail(
            Rect::new(cell.x + 7., cell.y + 4., 32., 32.),
            format!("@{}", animal.icon),
            16.,
        );
        f.left(
            Rect {
                x: cell.x + 48.,
                w: cell.w - 60.,
                ..cell
            },
            c.name(),
            BODY,
            WHITE,
        );
        f.hit(cell, Msg::Actor(i));
    }
    f.end_list(window);
    if b.selected().is_none() {
        f.label(list, tr(Key::NoCharactersYet), SMALL, f.palette.muted);
    }
}

fn details(f: &mut Frame, c: &Character, area: Rect, section: Section, o: &Offsets) {
    let height = match section {
        Section::Motion => 580.,
        Section::Transform => area.h.min(710.),
        Section::Pet => 420.,
    };
    let r = panel(f, Rect { h: height, ..area }, c.name());
    f.button(row(r, 56.), tr(Key::OpenWardrobe), Msg::Dress, Tone::Accent);
    for (i, (name, msg)) in [
        (tr(Key::Mirror), Msg::Mirror),
        (tr(Key::Gear), Msg::Dialog(Modal::Equipment)),
        (tr(Key::Emote), Msg::Dialog(Modal::Emote)),
    ]
    .into_iter()
    .enumerate()
    {
        f.button(column(r, 98., i, 3), name, msg, Tone::Plain);
    }
    for (i, (name, s)) in [
        (tr(Key::Actions), Section::Motion),
        (tr(Key::Advanced), Section::Transform),
        (tr(Key::Pet), Section::Pet),
    ]
    .into_iter()
    .enumerate()
    {
        f.button(
            column(r, 140., i, 3),
            name,
            Msg::Section(s),
            selected(s == section),
        );
    }
    match section {
        Section::Motion => motion(f, r, c),
        Section::Transform => transform(f, r, c, o),
        Section::Pet => pet(f, r, c),
    }
}
fn control_row(r: Rect, y: f32) -> Rect {
    let h = 48.;
    Rect { h, ..row(r, y) }
}
fn motion(f: &mut Frame, r: Rect, c: &Character) {
    let action_frame = Rect::new(r.x + 4., r.y + 190., r.w - 8., 216.);
    f.shape(action_frame, Shape::Outline, Color { a: 0.17, ..WHITE });
    let names = [
        tr(Key::Idle),
        tr(Key::Run),
        tr(Key::Creep),
        tr(Key::CreepWalk),
        tr(Key::JumpRoll),
        tr(Key::JumpRollBack),
        tr(Key::UmbrellaLabel),
        tr(Key::Dive),
        tr(Key::Emotes),
    ];
    for (i, (a, name)) in Action::ALL.into_iter().zip(names).enumerate() {
        let y = 198. + (i / 2) as f32 * 42.;
        let rect = if i + 1 == names.len() {
            row(r, y)
        } else {
            column(r, y, i % 2, 2)
        };
        f.button(
            rect,
            name,
            Msg::Preset(a),
            selected(a == c.animation.action),
        );
    }
    let Some(t) = c.animation.tracks.get(c.animation.control_track) else {
        return;
    };
    let duration = c.duration().max(0.001);
    f.slider(
        control_row(r, 410.),
        tr(Key::Time),
        Field::Time,
        if t.looping {
            t.time.rem_euclid(duration)
        } else {
            t.time.min(duration)
        },
        0.,
        duration,
    );
    f.slider(
        control_row(r, 468.),
        tr(Key::Speed),
        Field::Speed,
        t.speed,
        0.,
        4.,
    );
    f.button(
        column(r, 526., 0, 2),
        if c.animation.paused {
            tr(Key::Play)
        } else {
            tr(Key::Pause)
        },
        Msg::Pause,
        Tone::Plain,
    );
    f.button(
        column(r, 526., 1, 2),
        tr(Key::Loop),
        Msg::Loop,
        selected(t.looping),
    );
}
fn transform(f: &mut Frame, r: Rect, c: &Character, o: &Offsets) {
    let p = &c.placement;
    let pitch = 58.;
    let list = f.list(
        List::Transform,
        Rect {
            y: r.y + 192.,
            h: r.h - 246.,
            ..r
        },
        8,
        pitch,
        1,
        o,
    );
    for (i, (name, key, v, min, max)) in [
        (tr(Key::PositionX), Field::X, p.position[0], -8.88, 8.88),
        (tr(Key::Depth), Field::Depth, p.position[1], -5., 4.5),
        (
            tr(Key::Height),
            Field::Height,
            p.height - p.position[1],
            -5. - p.position[1],
            8. - p.position[1],
        ),
        (tr(Key::Size), Field::Size, p.scale, 0.05, 3.),
        (tr(Key::Rotation), Field::Angle, p.rotation, -180., 180.),
        (
            tr(Key::RelAngle),
            Field::Target,
            p.target_angle,
            -180.,
            180.,
        ),
        (tr(Key::Shadow), Field::Shadow, p.shadow_alpha, 0., 1.),
        (tr(Key::Level), Field::Level, c.level as f32, 0., 999.),
    ]
    .into_iter()
    .skip(list.first)
    .take(list.count)
    .enumerate()
    {
        f.slider(
            control_row(r, 196. + i as f32 * pitch - list.shift),
            name,
            key,
            v,
            min,
            max,
        );
    }
    f.end_list(list);
    f.button(
        column(r, r.h - 54., 0, 2),
        tr(Key::EditColor),
        Msg::Dialog(Modal::Color),
        Tone::Plain,
    );
    f.button(
        column(r, r.h - 54., 1, 2),
        tr(Key::RemoveCharacter),
        Msg::Dialog(Modal::Delete),
        Tone::Accent,
    );
}
fn pet(f: &mut Frame, r: Rect, c: &Character) {
    let p = &c.placement;
    f.button(
        row(r, 198.),
        tr(Key::MirrorPet),
        Msg::PetMirror,
        selected(!p.pet_face_right),
    );
    f.button(
        row(r, 240.),
        if p.pet_reference == ReferenceFrame::World {
            tr(Key::FixedInScene)
        } else {
            tr(Key::FollowCharacter)
        },
        Msg::Reference,
        Tone::Plain,
    );
    f.slider(
        control_row(r, 294.),
        tr(Key::PositionX),
        Field::PetX,
        p.pet_position[0],
        -12.,
        12.,
    );
    f.slider(
        control_row(r, 352.),
        tr(Key::Depth),
        Field::PetY,
        p.pet_position[1],
        -8.,
        8.,
    );
}

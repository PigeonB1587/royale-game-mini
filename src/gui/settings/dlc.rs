//! Keep the base package and import action visible while browsing installed DLC.
use super::*;
use crate::dlc::{Library, MAIN_VERSION};

const PITCH: f32 = 92.;

pub(super) fn view(
    f: &mut Frame,
    body: Rect,
    library: &Library,
    remove: Option<usize>,
    offsets: &Offsets,
    language: &str,
) {
    let import = Rect::new(body.right() - 180., body.y + 16., 160., 42.);
    f.left(
        Rect::new(body.x + 24., import.y, body.w - 220., import.h),
        tr(Key::Packages),
        26,
        f.palette.text,
    );
    f.button(
        import,
        tr(Key::ImportZip),
        Msg::Prompt(Prompt::Dlc),
        Tone::Primary,
    );

    let main = Rect::new(
        body.x + 16.,
        import.bottom() + 16.,
        body.w - 32.,
        PITCH - GAP,
    );
    f.shape(main, Shape::Card, SELECTION);
    package(f, main, tr(Key::MainPackage), MAIN_VERSION, ON_SELECTION);
    f.label(action(main), tr(Key::Active), BODY, ON_SELECTION);

    let heading = Rect::new(main.x + 10., main.bottom() + 10., main.w - 20., 32.);
    f.left(
        heading,
        format!("{}  ·  {}", tr(Key::InstalledDlc), library.installed.len()),
        SMALL,
        f.palette.muted,
    );
    let top = heading.bottom() + 4.;
    let area = Rect::new(main.x, top, main.w, body.bottom() - top - 14.);
    let count = library.installed.len() + library.errors.len();
    if count == 0 {
        f.label(area, tr(Key::NoDlc), BODY, f.palette.muted);
    }
    let window = f.list(List::Dlc, area, count, PITCH, 1, offsets);
    for i in window.first..count.min(window.first + window.count) {
        let y = area.y + (i - window.first) as f32 * PITCH - window.shift;
        let r = Rect::new(area.x, y, area.w, PITCH - GAP);
        f.shape(r, Shape::Card, f.palette.control);
        if let Some(p) = library.installed.get(i) {
            let m = &p.manifest;
            let detail = format!(
                "v{}  ·  Spine {}  ·  {}: {}",
                m.version,
                m.spine,
                tr(Key::Outfit),
                p.ids.len()
            );
            package(f, r, m.display_name(language), &detail, f.palette.muted);
            let button = action(r);
            f.shape(button, Shape::Button, ROW_COLOR);
            f.label(button, tr(Key::Uninstall), BODY, f.palette.text);
            f.hit(button, Msg::Dialog(Modal::Settings(Page::Dlc(Some(i)))));
        } else {
            let error = &library.errors[i - library.installed.len()];
            f.left(super::super::layout::inset(r, PAD), error, SMALL, FLAME);
        }
    }
    f.end_list(window);
    if let Some(i) = remove
        && let Some(p) = library.installed.get(i)
    {
        confirm(f, i, p.manifest.display_name(language));
    }
}

fn action(r: Rect) -> Rect {
    Rect::new(
        r.right() - PAD - ROW * 4.,
        r.center().y - ROW / 2.,
        ROW * 4.,
        ROW,
    )
}

fn package(f: &mut Frame, r: Rect, title: &str, detail: &str, muted: Color) {
    let x = r.x + 20.;
    let width = action(r).x - x - PAD;
    f.left(
        Rect::new(x, r.y + 12., width, 32.),
        title,
        TITLE,
        f.palette.text,
    );
    f.left(Rect::new(x, r.y + 45., width, 24.), detail, SMALL, muted);
}

fn confirm(f: &mut Frame, i: usize, name: &str) {
    let r = f.dialog(ROW * 16., ROW * 6.);
    let line = Rect::new(r.x + 2. * PAD, r.y + PAD, r.w - 4. * PAD, ROW);
    f.title(line, format!("{} · {name}", tr(Key::Uninstall)));
    f.label(
        Rect {
            y: line.bottom() + PAD,
            ..line
        },
        tr(Key::DlcRestore),
        BODY,
        f.palette.muted,
    );
    let cancel = Rect::new(
        line.x,
        r.bottom() - ROW - 2. * PAD,
        line.w * 0.5 - GAP,
        ROW + GAP,
    );
    f.button(cancel, tr(Key::Cancel), Msg::Back, Tone::Plain);
    f.button(
        Rect {
            x: cancel.right() + 2. * GAP,
            ..cancel
        },
        tr(Key::Remove),
        Msg::RemoveDlc(i),
        Tone::Accent,
    );
}

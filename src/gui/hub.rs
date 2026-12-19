use super::{design::*, frame::*, message::*};
use crate::i18n::{Key, tr};
use crate::project::Project;
use macroquad::prelude::*;

#[derive(Default)]
pub(super) enum Library {
    #[default]
    Loading,
    Empty,
    Cancelled,
    Ready(Vec<Project>),
    Error,
}
#[derive(Default)]
pub(super) struct Hub {
    pub library: Library,
    pub index: usize,
    pub query: String,
}
impl Hub {
    pub fn current(&self) -> Option<&Project> {
        if let Library::Ready(items) = &self.library {
            items.get(self.index)
        } else {
            None
        }
    }
    pub fn load(&mut self, items: Vec<Project>, recent: Option<&str>) {
        self.query.clear();
        self.index = items
            .iter()
            .position(|p| Some(p.id.as_str()) == recent)
            .unwrap_or(0);
        self.library = if items.is_empty() {
            Library::Empty
        } else {
            Library::Ready(items)
        };
    }
    fn matches(&self, p: &Project) -> bool {
        self.query.is_empty() || p.name.to_lowercase().contains(&self.query)
    }
    pub fn find(&mut self, query: String) {
        self.query = query.trim().to_lowercase();
        if let Library::Ready(items) = &self.library {
            self.index = items
                .iter()
                .position(|p| self.matches(p))
                .unwrap_or(items.len());
        }
    }
    pub fn view(&self, f: &mut Frame, offsets: &Offsets) {
        let s = f.size;
        f.paint.push((
            Rect::new(0., 0., s.x, s.y),
            Paint::Solid(Color { a: 0.25, ..INK }),
        ));
        f.left(
            Rect::new(54., 30., (s.x - 250.).max(0.), 52.),
            "royale-game-mini",
            HERO,
            WHITE,
        );
        let settings = Rect::new(s.x - 176., 34., 120., 44.);
        f.button(
            settings,
            tr(Key::HubSettings),
            Msg::Dialog(Modal::Settings(Page::General)),
            Tone::Plain,
        );
        f.art(
            Rect::new(settings.x + 14., settings.y + 10., 24., 24.),
            "assets/ui/lobby/NewMenuSideMenuGear.png",
            f.palette.text,
            0.,
        );
        let r = Rect::new(54., 110., (s.x * 0.49).min(750.), s.y - 218.);
        f.panel(r, Shape::Panel);
        f.left(
            Rect::new(r.x + 24., r.y + 16., 184., 40.),
            tr(Key::MyProjects),
            26,
            f.palette.text,
        );
        let search = Rect::new(r.right() - 254., r.y + 16., 234., 42.);
        f.search(search, &self.query, tr(Key::SearchProjects), Prompt::Find);
        match &self.library {
            Library::Ready(items) => self.list(f, r, items, offsets),
            Library::Loading => f.title(row(r, 160.), tr(Key::LoadingProjects)),
            Library::Empty => f.title(row(r, 160.), tr(Key::NoProjectsYet)),
            Library::Cancelled => f.button(
                row(r, 160.),
                tr(Key::CanceledReload),
                Msg::Refresh,
                Tone::Plain,
            ),
            Library::Error => f.button(
                row(r, 160.),
                tr(Key::LoadFailedRetry),
                Msg::Refresh,
                Tone::Accent,
            ),
        }
        self.overview(f);
        let dock = Rect::new(s.x * 0.5 - 192., s.y - 86., 384., 62.);
        f.panel(dock, Shape::Panel);
        for (i, (label, prompt)) in [
            (tr(Key::AddProject), Prompt::Create),
            (tr(Key::ImportProject), Prompt::Import),
        ]
        .into_iter()
        .enumerate()
        {
            f.button(
                Rect::new(dock.x + PAD + i as f32 * 184., dock.y + 10., 176., 42.),
                label,
                Msg::Prompt(prompt),
                if i == 0 { Tone::Primary } else { Tone::Plain },
            );
        }
    }
    fn list(&self, f: &mut Frame, r: Rect, items: &[Project], offsets: &Offsets) {
        let area = Rect::new(r.x + 16., r.y + 98., r.w - 32., r.h - 112.);
        let found: Vec<_> = items
            .iter()
            .enumerate()
            .filter(|(_, p)| self.matches(p))
            .collect();
        if found.is_empty() {
            f.title(row(r, 154.), tr(Key::NoMatchingProjects));
        }
        let meta = area.right() - 145.;
        f.left(
            Rect::new(area.x + 10., r.y + 62., 260., 32.),
            format!("{}  ·  {}", tr(Key::RecentlyEdited), found.len()),
            SMALL,
            f.palette.muted,
        );
        f.left(
            Rect::new(meta, r.y + 62., 88., 32.),
            tr(Key::Canvas),
            SMALL,
            f.palette.muted,
        );
        f.left(
            Rect::new(meta + 76., r.y + 62., 64., 32.),
            tr(Key::Cast),
            SMALL,
            f.palette.muted,
        );
        const PITCH: f32 = 92.;
        let window = f.list(List::Projects, area, found.len(), PITCH, 1, offsets);
        for (j, (i, p)) in found
            .into_iter()
            .skip(window.first)
            .take(window.count)
            .enumerate()
        {
            let b = Rect::new(
                area.x,
                area.y + j as f32 * PITCH - window.shift,
                area.w,
                PITCH - GAP,
            );
            f.shape(
                b,
                Shape::Card,
                if self.index == i {
                    SELECTION
                } else {
                    f.palette.control
                },
            );
            f.paint.push((
                Rect::new(b.x + 12., b.y + 11., 110., 62.),
                Paint::Image(thumb(p), WHITE, 0., 10., None, true),
            ));
            let x = b.x + 140.;
            let ink = if self.index == i {
                ON_SELECTION
            } else {
                f.palette.text
            };
            let muted = if self.index == i {
                ON_SELECTION
            } else {
                f.palette.muted
            };
            f.left(
                Rect::new(x, b.y + 12., meta - x - 10., 32.),
                &p.name,
                TITLE,
                ink,
            );
            f.left(
                Rect::new(x, b.y + 45., meta - x - 10., 24.),
                edited(p),
                SMALL,
                muted,
            );
            f.left(Rect::new(meta, b.y, 70., b.h), &p.canvas_ratio, BODY, ink);
            f.left(
                Rect::new(meta + 76., b.y, 66., b.h),
                p.character_count.to_string(),
                BODY,
                ink,
            );
            f.tile_hit(b, Msg::Select(i), Shape::CardOutline);
        }
        f.end_list(window);
    }
    fn overview(&self, f: &mut Frame) {
        let x = f.size.x - 490.;
        let y = f.size.y * 0.5 - 196.;
        let Some(p) = self.current() else { return };
        let r = Rect::new(x, y, 434., 390.);
        f.panel(r, Shape::Panel);
        f.left(
            Rect::new(x + 25., y + 14., 384., 36.),
            &p.name,
            TITLE,
            f.palette.text,
        );
        f.thumbnail(Rect::new(x + 25., y + 60., 384., 216.), thumb(p), 18.);
        f.left(
            Rect::new(x + 25., y + 282., 236., 34.),
            edited(p),
            SMALL,
            f.palette.muted,
        );
        f.left(
            Rect::new(x + 276., y + 282., 145., 34.),
            format!(
                "{}   ·   {}: {}",
                p.canvas_ratio,
                tr(Key::Cast),
                p.character_count
            ),
            SMALL,
            f.palette.text,
        );
        f.button(
            Rect::new(x + 24., y + 326., 386., 44.),
            tr(Key::OpenProject),
            Msg::Open,
            Tone::Primary,
        );
    }
}
fn edited(p: &Project) -> String {
    chrono::DateTime::parse_from_rfc3339(&p.updated_at)
        .map(|time| {
            format!(
                "{}  {}",
                tr(Key::Edited),
                time.with_timezone(&chrono::Local).format("%Y-%m-%d  %H:%M")
            )
        })
        .unwrap_or_else(|_| format!("{}  —", tr(Key::Edited)))
}
fn thumb(p: &Project) -> String {
    p.directory()
        .join("thumbnail.png")
        .to_string_lossy()
        .into_owned()
}

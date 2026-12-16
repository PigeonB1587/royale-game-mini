use super::super::jobs::{self, Done};
use super::*;
use crate::i18n::{Key, tr};
use crate::{booth::PsdMode, recorder::Options};
impl App {
    pub(super) fn output(&mut self, b: &mut Booth, msg: Msg) -> Result<(), String> {
        let dir = b.project_directory()?;
        let p = &self.prefs;
        let (w, h) = self.studio.dimensions(if msg == Msg::Gif {
            p.gif_longest
        } else {
            p.photo_longest
        });
        match msg {
            Msg::Photo => {
                let pixels = b.capture_pixels(w, h)?;
                self.job.start(tr(Key::SavePhoto), move || {
                    jobs::photo(dir.join("photos"), w, h, pixels)
                })?;
            }
            Msg::Gif => {
                if let Some(reason) = self.studio.encoder.blocker() {
                    return Err(reason.into());
                }
                let options = Options {
                    width: w,
                    height: h,
                    fps: p.gif_fps,
                    colors: p.gif_colors,
                    dither: p.gif_colors > 64,
                };
                self.studio.recorder.start(b, options, &dir.join("gifs"))?;
            }
            _ => {
                let mode = if msg == Msg::Psd {
                    PsdMode::Stage
                } else {
                    PsdMode::Adventure
                };
                let snapshot = b.psd_snapshot(w, h, mode)?;
                self.job.start(tr(Key::ExportPsd), move || {
                    snapshot.publish(&dir.join("psd")).map(Done::Output)
                })?;
            }
        }
        Ok(())
    }
}

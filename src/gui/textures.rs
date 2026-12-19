//! Decode visible UI images on one worker; only the render thread creates textures.
use super::{
    frame::{Frame, MOVE_ICON, Paint},
    icons,
};
use macroquad::prelude::*;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{Arc, Condvar, Mutex, mpsc},
};

const QUEUE_LIMIT: usize = 64;
const UPLOAD_LIMIT: usize = 8;
// Spread GPU texture creation across more frames while the wardrobe is active.
const WARDROBE_UPLOAD_LIMIT: usize = 2;
const CACHE_LIMIT: usize = 192;

#[derive(Clone, PartialEq, Eq, Hash)]
struct Request {
    key: String,
    revision: u64,
}

#[derive(Default)]
struct Work {
    pending: VecDeque<Request>,
    active: HashSet<Request>,
    stopped: bool,
}

impl Work {
    fn replace(&mut self, requests: impl IntoIterator<Item = Request>) {
        self.pending.clear();
        self.pending.extend(
            requests
                .into_iter()
                .filter(|r| !self.active.contains(r))
                .take(QUEUE_LIMIT),
        );
    }

    fn take(&mut self) -> Option<Request> {
        let request = self.pending.pop_front()?;
        self.active.insert(request.clone());
        Some(request)
    }
}

#[derive(Default)]
struct Queue {
    work: Mutex<Work>,
    wake: Condvar,
}

pub(super) struct Cache {
    queue: Arc<Queue>,
    recv: mpsc::Receiver<(Request, Result<Image, String>)>,
    entries: HashMap<String, (u64, Option<Texture2D>)>,
    generation: u64,
    thumb_revision: u64,
}

fn decode(key: &str) -> Result<Image, String> {
    if let Some(icon) = key.strip_prefix('@') {
        let path = icons::path(icon);
        let image = crate::assets::decode_png(&path);
        if image.is_err() && path != icons::FALLBACK {
            return crate::assets::decode_png(icons::FALLBACK);
        }
        image
    } else {
        crate::assets::decode_png(key)
    }
}

fn visible_images(f: &Frame) -> impl Iterator<Item = &str> {
    let viewport = Rect::new(0., 0., f.size.x, f.size.y);
    let mut clip = viewport;
    f.paint.iter().filter_map(move |(rect, paint)| match paint {
        Paint::Clip(..) => {
            clip = viewport.intersect(*rect).unwrap_or_default();
            None
        }
        Paint::EndClip => {
            clip = viewport;
            None
        }
        // Include transparent hover art so it's ready when the pointer arrives.
        Paint::Image(key, ..) if rect.intersect(clip).is_some_and(|r| r.w > 0. && r.h > 0.) => {
            Some(key.as_str())
        }
        _ => None,
    })
}

impl Cache {
    pub fn invalidate_thumbs(&mut self) {
        self.thumb_revision += 1;
        self.entries
            .retain(|k, _| !k.ends_with("thumbnail.png") && !k.starts_with("@DLC/"));
    }

    pub fn new() -> std::io::Result<Self> {
        let queue = Arc::new(Queue::default());
        let worker = Arc::clone(&queue);
        let (results, recv) = mpsc::sync_channel(UPLOAD_LIMIT);
        std::thread::Builder::new()
            .name("ui-images".into())
            .spawn(move || {
                loop {
                    let request = {
                        let work = worker.work.lock().unwrap();
                        let mut work = worker
                            .wake
                            .wait_while(work, |w| !w.stopped && w.pending.is_empty())
                            .unwrap();
                        if work.stopped {
                            break;
                        }
                        work.take().unwrap()
                    };
                    let image = decode(&request.key);
                    if results.send((request, image)).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self {
            queue,
            recv,
            entries: HashMap::new(),
            generation: 0,
            thumb_revision: 0,
        })
    }

    pub fn get(&self, key: &str) -> Option<&Texture2D> {
        self.entries
            .get(key)
            .and_then(|(_, texture)| texture.as_ref())
    }

    pub fn pump(&mut self, f: &Frame, wardrobe: bool) -> Result<(), String> {
        self.generation += 1;
        let backgrounds = wardrobe.then_some([
            "assets/ui/studio/UndergroundBGCustomize.png",
            "assets/ui/studio/UndergroundBGLab.png",
        ]);
        let marker = f.move_marker.is_some().then_some(MOVE_ICON);
        let mut visible = HashSet::new();
        let (art, icons): (Vec<_>, Vec<_>) = marker
            .into_iter()
            .chain(visible_images(f))
            .filter(|key| visible.insert(*key))
            .partition(|key| !key.starts_with('@'));
        visible.extend(backgrounds.into_iter().flatten());
        let revision = |key: &str| {
            if key.ends_with("thumbnail.png") || key.starts_with("@DLC/") {
                self.thumb_revision
            } else {
                0
            }
        };

        let requests = art
            .into_iter()
            .chain(backgrounds.into_iter().flatten())
            .chain(icons)
            .filter_map(|key| {
                if let Some((last_used, _)) = self.entries.get_mut(key) {
                    *last_used = self.generation;
                    None
                } else {
                    Some(Request {
                        key: key.to_owned(),
                        revision: revision(key),
                    })
                }
            })
            .collect::<Vec<_>>();
        {
            // Replace queued work rather than waiting for an old category to drain.
            // The worker never holds this lock during I/O or decoding.
            let mut work = self.queue.work.lock().unwrap();
            work.replace(requests);
            self.queue.wake.notify_one();
        }

        let mut completed = Vec::new();
        let upload_limit = if wardrobe {
            WARDROBE_UPLOAD_LIMIT
        } else {
            UPLOAD_LIMIT
        };
        for _ in 0..upload_limit {
            let (request, image) = match self.recv.try_recv() {
                Ok(v) => v,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(_) => return Err("Image decoder disconnected".into()),
            };
            if visible.contains(request.key.as_str()) && request.revision == revision(&request.key)
            {
                let texture = match image {
                    Ok(i) => Some(Texture2D::from_image(&i)),
                    Err(e) => {
                        tracing::warn!("{}: {e}", request.key);
                        None
                    }
                };
                self.entries
                    .insert(request.key.clone(), (self.generation, texture));
            }
            completed.push(request);
        }
        if !completed.is_empty() {
            let mut work = self.queue.work.lock().unwrap();
            for request in completed {
                work.active.remove(&request);
            }
        }

        if self.entries.len() > CACHE_LIMIT {
            // Keep recently visited icons when scrolling back instead of flushing
            // every offscreen texture as soon as the limit is reached.
            let mut unused: Vec<_> = self
                .entries
                .iter()
                .filter(|(_, (n, _))| *n != self.generation)
                .map(|(key, (n, _))| (*n, key.clone()))
                .collect();
            unused.sort_unstable();
            let excess = self.entries.len() - CACHE_LIMIT;
            for (_, key) in unused.into_iter().take(excess) {
                self.entries.remove(&key);
            }
        }
        Ok(())
    }
}

impl Drop for Cache {
    fn drop(&mut self) {
        self.queue.work.lock().unwrap().stopped = true;
        self.queue.wake.notify_one();
        // Dropping recv also releases a worker blocked on a full results channel.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::frame::{List, Offsets};

    #[test]
    fn requests_visible_and_partially_visible_tiles_only() {
        let mut frame = Frame::new(vec2(300., 200.));
        let area = Rect::new(50., 50., 100., 100.);
        let window = frame.list(List::Items, area, 4, 50., 1, &Offsets::default());
        frame.image(Rect::new(100., 130., 40., 50.), "@partial");
        frame.image(Rect::new(100., 150., 40., 30.), "@clipped");
        frame.end_list(window);
        frame.image(Rect::new(100., 150., 40., 30.), "@outside-list");
        frame.image(Rect::new(300., 30., 40., 20.), "@outside-screen");
        assert_eq!(
            visible_images(&frame).collect::<Vec<_>>(),
            ["@partial", "@outside-list"]
        );
    }

    #[test]
    fn changing_view_replaces_pending_work_without_repeating_active_decodes() {
        let request = |key: &str, revision| Request {
            key: key.into(),
            revision,
        };
        let mut work = Work::default();
        work.replace((0..100).map(|i| request(&format!("@animal-{i}"), 0)));
        assert_eq!(work.pending.len(), QUEUE_LIMIT);
        let active = work.take().unwrap();
        work.replace([active, request("@outfit", 0)]);
        assert_eq!(work.take().unwrap().key, "@outfit");
        assert!(work.take().is_none());

        work.replace([request("thumbnail.png", 0)]);
        work.take().unwrap();
        work.replace([request("thumbnail.png", 1)]);
        assert_eq!(work.take().unwrap().revision, 1);
    }

    #[test]
    fn worker_decodes_missing_icon_to_fallback_without_gpu_access() {
        let cache = Cache::new().unwrap();
        let key = "@missing-test-icon";
        let request = Request {
            key: key.into(),
            revision: 0,
        };
        cache.queue.work.lock().unwrap().replace([request]);
        cache.queue.wake.notify_one();
        assert!(cache.get(key).is_none());
        let (done, image) = cache
            .recv
            .recv_timeout(std::time::Duration::from_secs(3))
            .unwrap();
        let expected = crate::assets::decode_png(icons::FALLBACK).unwrap();
        assert_eq!(done.key, key);
        assert_eq!(image.unwrap().bytes, expected.bytes);
    }
}

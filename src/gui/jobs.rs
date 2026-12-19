//! One foreground operation at a time. Results own CPU data only.
use crate::i18n::{Key, tr};
use crate::{
    model::{CharacterFile, SceneFile},
    project::{Project, ProjectFile},
};
use std::{fmt, path::PathBuf, sync::mpsc, thread, time::Instant};

pub(super) enum Done {
    Dlc(crate::wardrobe::Catalog),
    Library(Vec<Project>),
    Open(Project, CharacterFile, SceneFile),
    Import(ProjectFile),
    Saved(Project, bool),
    Created(Project),
    Renamed(Project),
    Output(PathBuf),
}
#[derive(Debug)]
pub(super) enum Failure {
    Busy,
    Spawn(std::io::Error),
    Stopped(&'static str),
    Timeout(&'static str),
    Operation(&'static str, String),
}
impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Busy => f.write_str(tr(Key::PleaseWaitForTheCurrentTask)),
            Self::Spawn(e) => write!(f, "{} · {e}", tr(Key::Failed)),
            Self::Stopped(job) => write!(f, "{job} · {}", tr(Key::Failed)),
            Self::Timeout(job) => write!(f, "{job} · {}", tr(Key::TimedOut)),
            Self::Operation(job, e) => write!(f, "{job} · {} · {e}", tr(Key::Failed)),
        }
    }
}
impl std::error::Error for Failure {}
impl From<Failure> for String {
    fn from(e: Failure) -> Self {
        e.to_string()
    }
}
struct Task<T> {
    name: &'static str,
    recv: mpsc::Receiver<Result<T, String>>,
    started: Instant,
    read_only: bool,
    worker: thread::JoinHandle<()>,
}
pub(super) struct Job<T> {
    active: Option<Task<T>>,
    // A system read cannot be interrupted portably. Keep its slot until it returns.
    draining: Option<thread::JoinHandle<()>>,
}
impl<T> Default for Job<T> {
    fn default() -> Self {
        Self {
            active: None,
            draining: None,
        }
    }
}
impl<T: Send + 'static> Job<T> {
    pub fn busy(&self) -> bool {
        self.active.is_some()
    }
    pub fn status(&self) -> Option<String> {
        self.active.as_ref().map(|t| {
            let suffix = if t.read_only {
                tr(Key::CancelHint)
            } else if t.started.elapsed().as_secs() > 30 {
                tr(Key::PleaseWaitForTheCurrentTask)
            } else {
                "…"
            };
            format!("{}{suffix}", t.name)
        })
    }
    pub fn read(
        &mut self,
        name: &'static str,
        work: impl FnOnce() -> Result<T, String> + Send + 'static,
    ) -> Result<(), Failure> {
        if self
            .draining
            .as_ref()
            .is_some_and(|worker| !worker.is_finished())
        {
            return Err(Failure::Busy);
        }
        self.draining = None;
        self.spawn(name, true, work)
    }
    pub fn cancel_read(&mut self) -> bool {
        if let Some(t) = self.active.take_if(|t| t.read_only) {
            self.draining = Some(t.worker);
            return true;
        }
        false
    }
    pub fn start(
        &mut self,
        name: &'static str,
        work: impl FnOnce() -> Result<T, String> + Send + 'static,
    ) -> Result<(), Failure> {
        self.spawn(name, false, work)
    }
    fn spawn(
        &mut self,
        name: &'static str,
        read_only: bool,
        work: impl FnOnce() -> Result<T, String> + Send + 'static,
    ) -> Result<(), Failure> {
        if self.busy() {
            return Err(Failure::Busy);
        }
        let (send, recv) = mpsc::sync_channel(1);
        let worker = thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                let _ = send.send(work());
            })
            .map_err(Failure::Spawn)?;
        self.active = Some(Task {
            worker,
            read_only,
            name,
            recv,
            started: Instant::now(),
        });
        Ok(())
    }
    pub fn poll(&mut self) -> Option<Result<T, Failure>> {
        let t = self.active.as_ref()?;
        if t.read_only && t.started.elapsed().as_secs() >= 60 {
            let name = t.name;
            self.cancel_read();
            return Some(Err(Failure::Timeout(name)));
        }
        let result = match t.recv.try_recv() {
            Ok(v) => v.map_err(|e| Failure::Operation(t.name, e)),
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(_) => Err(Failure::Stopped(t.name)),
        };
        self.active = None;
        Some(result)
    }
}
pub(super) fn photo(dir: PathBuf, w: u32, h: u32, pixels: Vec<u8>) -> Result<Done, String> {
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = chrono::Local::now().format("%Y%m%d%H%M%S").to_string();
    let mut path = dir.join(format!("{name}.png"));
    if path.exists() {
        path = dir.join(format!("{name}-{}.png", crate::persistence::new_id()));
    }
    let file = std::fs::File::create_new(&path).map_err(|e| e.to_string())?;
    if let Err(e) = image::ImageEncoder::write_image(
        image::codecs::png::PngEncoder::new(file),
        &pixels,
        w,
        h,
        image::ColorType::Rgba8,
    ) {
        let _ = std::fs::remove_file(&path);
        return Err(e.to_string());
    }
    Ok(Done::Output(path))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timed_out_reads_cannot_publish_late_results_or_queue_more_reads() {
        let mut job = Job::default();
        let (send, recv) = mpsc::sync_channel(1);
        job.read("read", move || recv.recv().map_err(|e| e.to_string()))
            .unwrap();
        job.active.as_mut().unwrap().started -= std::time::Duration::from_secs(61);
        assert!(matches!(job.poll(), Some(Err(Failure::Timeout("read")))));
        assert!(matches!(job.read("other", || Ok(2)), Err(Failure::Busy)));
        send.send(1).unwrap();
        job.draining.take().unwrap().join().unwrap();
        assert!(job.poll().is_none());
        job.start("save", || Ok(3)).unwrap();
        assert!(!job.cancel_read());
    }
    #[test]
    fn prevents_overlapping_file_writes_and_reports_worker_panic() {
        let mut j = Job::<()>::default();
        j.start("test", || panic!("test")).unwrap();
        assert!(matches!(j.start("other", || Ok(())), Err(Failure::Busy)));
        let start = Instant::now();
        while start.elapsed().as_secs() < 3 {
            if let Some(result) = j.poll() {
                assert!(matches!(result, Err(Failure::Stopped("test"))));
                assert!(!j.busy());
                return;
            }
            thread::yield_now();
        }
        panic!("worker did not exit");
    }
}

//! Only acknowledge the snapshot that the filesystem actually accepted.
use super::{Instant, Job, Preferences, notifications};
use crate::i18n::{Key, tr};
use std::time::Duration;

pub(super) struct Autosave {
    job: Job<Preferences>,
    saved: Preferences,
    retry_at: Option<Instant>,
    final_attempt: bool,
}
impl Autosave {
    pub fn new(saved: Preferences) -> Self {
        Self {
            job: Job::default(),
            saved,
            retry_at: None,
            final_attempt: false,
        }
    }
    pub fn busy(&self) -> bool {
        self.job.busy()
    }

    pub fn tick(&mut self, prefs: &Preferences, exiting: bool) {
        if let Some(result) = self.job.poll() {
            match result {
                Ok(saved) => {
                    self.saved = saved;
                    self.retry_at = None;
                }
                Err(e) => self.failed(e),
            }
        }
        if self.busy() || &self.saved == prefs || self.final_attempt {
            return;
        }
        if !exiting && self.retry_at.is_some_and(|at| Instant::now() < at) {
            return;
        }
        self.final_attempt = exiting;
        let snapshot = prefs.clone();
        if let Err(e) = self.job.start(tr(Key::SaveSettings), move || {
            snapshot.save()?;
            Ok(snapshot)
        }) {
            self.failed(e);
        }
    }

    fn failed(&mut self, error: impl std::fmt::Display) {
        notifications::error(error.to_string());
        self.retry_at = Some(Instant::now() + Duration::from_secs(15));
    }
}

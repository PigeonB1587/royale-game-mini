use crate::i18n::{Key, tr};
use std::{
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(in crate::gui) enum Encoder {
    #[default]
    Idle,
    Checking(Receiver<Result<String, Key>>),
    Ready(String),
    Failed(Key),
}
impl Encoder {
    pub fn checking(&self) -> bool {
        matches!(self, Self::Checking(_))
    }
    pub fn blocker(&self) -> Option<&'static str> {
        match self {
            Self::Ready(_) => None,
            Self::Idle | Self::Checking(_) => Some(tr(Key::CheckingEncoder)),
            Self::Failed(reason) => Some(tr(*reason)),
        }
    }
    pub fn start(&mut self) {
        if self.checking() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        *self = match thread::Builder::new()
            .name("ffmpeg-version".into())
            .spawn(move || {
                let _ = tx.send(probe("ffmpeg"));
            }) {
            Ok(_) => Self::Checking(rx),
            Err(_) => Self::Failed(Key::EncoderError),
        };
    }
    pub fn poll(&mut self, visible: bool) {
        if visible && matches!(self, Self::Idle) {
            self.start();
        }
        if let Self::Checking(rx) = self {
            *self = match rx.try_recv() {
                Ok(Ok(version)) => Self::Ready(version),
                Ok(Err(reason)) => Self::Failed(reason),
                Err(mpsc::TryRecvError::Empty) => return,
                Err(_) => Self::Failed(Key::EncoderError),
            };
        }
    }
}
fn probe(program: &str) -> Result<String, Key> {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .arg("-version")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Key::MissingEncoder
            } else {
                Key::EncoderError
            }
        })?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return Err(Key::EncoderError),
            Ok(None) if start.elapsed() < Duration::from_secs(4) => {
                thread::sleep(Duration::from_millis(30))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Key::EncoderTimeout);
            }
        }
    }
    let out = child.wait_with_output().map_err(|_| Key::EncoderError)?;
    String::from_utf8_lossy(&out.stdout)
        .trim_start()
        .strip_prefix("ffmpeg version ")
        .and_then(|v| v.split_whitespace().next())
        .map(str::to_owned)
        .ok_or(Key::EncoderError)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_encoder_blocks_only_gif() {
        let mut encoder = Encoder::Failed(probe("./nonexistent-kanade-ffmpeg").unwrap_err());
        assert!(matches!(encoder, Encoder::Failed(Key::MissingEncoder)));
        let (tx, rx) = mpsc::channel();
        encoder = Encoder::Checking(rx);
        tx.send(Ok("7.1".into())).unwrap();
        encoder.poll(true);
        assert_eq!(encoder.blocker(), None);
    }
}

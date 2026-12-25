//! What the UI sees of a player. Tests drive a [`Feed`] themselves.

use std::sync::{Arc, Mutex};
use tokio::sync::Notify;

/// One picture of `width` × `height`, 4 bytes per pixel: blue, green, red and an opaque alpha.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Status {
    /// In seconds.
    pub time: f64,
    /// 0 until it is known.
    pub duration: f64,
    /// Up to where it is loaded without a gap, in seconds.
    pub buffered: f64,
    pub paused: bool,
    /// Waiting for data.
    pub loading: bool,
    /// At the end, where the last picture stays.
    pub ended: bool,
    /// What decodes the video, in mpv's words: `vaapi`, `nvdec-copy`… or `no` for the processor.
    /// Empty until it is known.
    pub decoder: String,
    /// Nothing more will play.
    pub error: Option<String>,
}

/// Why there is no player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewError {
    /// mpv's library isn't installed.
    NoLibrary(String),
    Other(String),
}

impl From<String> for PreviewError {
    fn from(message: String) -> Self {
        Self::Other(message)
    }
}

/// Plays until it is dropped.
pub trait Player: Send {
    /// What it shows. Only one can listen.
    fn feed(&self) -> Arc<Feed>;
    fn set_paused(&self, paused: bool);
    /// In seconds.
    fn seek(&self, time: f64);
    /// From 0 to 1.
    fn set_volume(&self, volume: f64);
    /// How large the pictures are from now on, in pixels. The video is fitted in.
    fn set_size(&self, width: u32, height: u32);
}

#[derive(Default)]
struct Latest {
    picture: Option<Picture>,
    status: Status,
}

/// Passes on the latest picture and status. Pictures nobody took in time are dropped, so a slow
/// window can't fill the memory.
#[derive(Default)]
pub struct Feed {
    latest: Mutex<Latest>,
    changed: Notify,
}

impl Feed {
    pub fn status(&self) -> Status {
        self.latest.lock().unwrap().status.clone()
    }

    pub fn show(&self, picture: Picture) {
        self.latest.lock().unwrap().picture = Some(picture);
        self.changed.notify_one();
    }

    pub fn update(&self, change: impl FnOnce(&mut Status)) {
        let mut latest = self.latest.lock().unwrap();
        let before = latest.status.clone();
        change(&mut latest.status);
        if latest.status != before {
            self.changed.notify_one();
        }
    }

    /// Waits for something new. The picture is `None` if it is still the same.
    pub async fn next(&self) -> (Option<Picture>, Status) {
        self.changed.notified().await;
        let mut latest = self.latest.lock().unwrap();
        (latest.picture.take(), latest.status.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::FutureExt;

    fn picture(width: u32) -> Picture {
        Picture { width, height: 1, pixels: vec![0; width as usize * 4] }
    }

    #[test]
    fn only_the_latest_is_passed_on() {
        let feed = Feed::default();
        assert!(feed.next().now_or_never().is_none());
        feed.show(picture(1));
        feed.show(picture(2));
        feed.update(|status| status.time = 3.);
        let (shown, status) = feed.next().now_or_never().unwrap();
        assert_eq!((shown, status.time), (Some(picture(2)), 3.));
        assert!(feed.next().now_or_never().is_none(), "nothing is told twice");

        feed.update(|status| status.time = 4.);
        assert_eq!(feed.next().now_or_never().unwrap().0, None, "the picture is still the same");
        feed.update(|status| status.time = 4.);
        assert!(feed.next().now_or_never().is_none(), "nothing changed");
    }
}

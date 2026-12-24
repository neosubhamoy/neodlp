//! The list of downloads as the UI keeps it, updated by the backend's events.

use crate::downloader::manager::ProgressEvent;
use crate::downloader::repo::DownloadState;
use std::ops::Deref;

/// A download with ffmpeg's live progress, which is never stored.
#[derive(Debug, Clone, PartialEq)]
pub struct Download {
    pub state: DownloadState,
    pub frame: Option<i64>,
    pub fps: Option<f64>,
}

impl Deref for Download {
    type Target = DownloadState;

    fn deref(&self) -> &DownloadState {
        &self.state
    }
}

impl From<DownloadState> for Download {
    fn from(state: DownloadState) -> Self {
        Self { state, frame: None, fps: None }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finished {
    Completed,
    Errored,
}

impl Finished {
    fn from_status(status: &str) -> Option<Self> {
        match status {
            "completed" => Some(Self::Completed),
            "errored" => Some(Self::Errored),
            _ => None,
        }
    }
}

/// Newest first.
#[derive(Debug, Clone, Default)]
pub struct Downloads(Vec<Download>);

impl Downloads {
    pub fn new(states: Vec<DownloadState>) -> Self {
        Self(states.into_iter().map(Download::from).collect())
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Download> {
        self.0.iter()
    }

    pub fn get(&self, id: &str) -> Option<&Download> {
        self.0.iter().find(|download| download.record.download_id == id)
    }

    fn get_mut(&mut self, id: &str) -> Option<&mut Download> {
        self.0.iter_mut().find(|download| download.record.download_id == id)
    }

    /// Adds or replaces a download. Returns how it ended if that is news, so it can be announced.
    pub fn upsert(&mut self, state: DownloadState) -> Option<Finished> {
        let finished = Finished::from_status(&state.record.download_status);
        match self.get_mut(&state.record.download_id) {
            Some(known) => {
                let is_news = known.record.download_status != state.record.download_status;
                *known = state.into();
                finished.filter(|_| is_news)
            }
            None => {
                self.0.insert(0, state.into());
                finished
            }
        }
    }

    /// Returns whether the download is known.
    pub fn apply_progress(&mut self, event: &ProgressEvent) -> bool {
        let Some(download) = self.get_mut(&event.download_id) else { return false };
        let row = &mut download.state.record;
        row.status = event.status.clone();
        if event.item.is_some() {
            row.item = event.item.clone();
        }
        row.progress = event.progress;
        row.speed = event.speed;
        row.downloaded = event.downloaded;
        row.total = event.total;
        row.eta = event.eta;
        download.frame = event.frame;
        download.fps = event.fps;
        true
    }

    /// Returns whether the download was known.
    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.0.len();
        self.0.retain(|download| download.record.download_id != id);
        self.0.len() < before
    }
}

/// `"title"`, or `playlist "title"` when several of its videos were selected.
fn display_name(download: &DownloadState) -> String {
    let row = &download.record;
    let several = row.playlist_indices.as_deref().is_some_and(|indices| indices.contains(','));
    match &download.playlist_title {
        Some(playlist) if several && row.playlist_id.is_some() => format!("playlist \"{playlist}\""),
        _ => format!("\"{}\"", download.title),
    }
}

pub fn completion_message(download: &DownloadState) -> String {
    format!("The download for {} has completed successfully.", display_name(download))
}

pub fn failure_message(download: &DownloadState) -> String {
    format!(
        "The download for {} failed because yt-dlp exited unexpectedly. Please try again later.",
        display_name(download)
    )
}

/// Explains why a download couldn't be started.
pub fn start_failure_message(error: &str) -> String {
    if error.contains("fetch video metadata") {
        "yt-dlp failed to fetch metadata. Please try again later.".into()
    } else if error.is_empty() {
        "Something went wrong while starting the download. Please try again later.".into()
    } else {
        error.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, status: &str) -> DownloadState {
        let mut row = DownloadState { title: format!("Title {id}"), ..Default::default() };
        row.record.download_id = id.into();
        row.record.download_status = status.into();
        row
    }

    fn progress(id: &str) -> ProgressEvent {
        ProgressEvent {
            download_id: id.into(),
            status: Some("downloading".into()),
            item: None,
            progress: Some(50.0),
            speed: Some(1000.0),
            downloaded: Some(500),
            total: Some(1000),
            eta: Some(3),
            frame: None,
            fps: None,
        }
    }

    fn list(ids: &[&str]) -> Downloads {
        Downloads::new(ids.iter().map(|id| row(id, "queued")).collect())
    }

    fn ids(downloads: &Downloads) -> Vec<&str> {
        downloads.iter().map(|d| d.record.download_id.as_str()).collect()
    }

    #[test]
    fn a_new_download_goes_first_and_a_known_one_stays_in_place() {
        let mut d = list(&["a", "b"]);
        d.upsert(row("c", "queued"));
        assert_eq!(ids(&d), ["c", "a", "b"]);
        d.upsert(row("b", "completed"));
        assert_eq!(ids(&d), ["c", "a", "b"]);
        assert_eq!(d.get("b").unwrap().record.download_status, "completed");
    }

    #[test]
    fn progress_updates_the_live_fields_of_one_download() {
        let mut d = list(&["a", "b"]);
        assert!(d.apply_progress(&progress("a")));
        let a = &d.get("a").unwrap().record;
        assert_eq!((a.status.as_deref(), a.progress, a.speed), (Some("downloading"), Some(50.0), Some(1000.0)));
        assert_eq!((a.downloaded, a.total, a.eta), (Some(500), Some(1000), Some(3)));
        assert_eq!(d.get("b").unwrap().record.progress, None);
        assert!(!d.apply_progress(&progress("zzz")));
    }

    #[test]
    fn ffmpeg_progress_is_carried_until_the_next_normal_update() {
        let mut d = list(&["a"]);
        d.apply_progress(&ProgressEvent { frame: Some(11456), fps: Some(49.0), ..progress("a") });
        assert_eq!((d.get("a").unwrap().frame, d.get("a").unwrap().fps), (Some(11456), Some(49.0)));
        d.apply_progress(&progress("a"));
        assert_eq!((d.get("a").unwrap().frame, d.get("a").unwrap().fps), (None, None));
    }

    #[test]
    fn the_playlist_item_stays_until_an_event_carries_another() {
        let mut d = list(&["a"]);
        d.apply_progress(&ProgressEvent { item: Some("2/5".into()), ..progress("a") });
        d.apply_progress(&progress("a"));
        assert_eq!(d.get("a").unwrap().record.item.as_deref(), Some("2/5"));
        d.apply_progress(&ProgressEvent { item: Some("3/5".into()), ..progress("a") });
        assert_eq!(d.get("a").unwrap().record.item.as_deref(), Some("3/5"));
    }

    #[test]
    fn removing_an_unknown_download_changes_nothing() {
        let mut d = list(&["a", "b"]);
        assert!(d.remove("a"));
        assert!(!d.remove("a"));
        assert_eq!(ids(&d), ["b"]);
    }

    #[test]
    fn only_newly_finished_downloads_are_announced() {
        let mut d = Downloads::new(vec![row("a", "downloading")]);
        assert_eq!(d.upsert(row("a", "paused")), None);
        assert_eq!(d.upsert(row("a", "completed")), Some(Finished::Completed));
        assert_eq!(d.upsert(row("a", "completed")), None, "already known");
        assert_eq!(d.upsert(row("a", "errored")), Some(Finished::Errored));
        assert_eq!(d.upsert(row("new", "errored")), Some(Finished::Errored));
        assert_eq!(d.upsert(row("other", "queued")), None);
    }

    #[test]
    fn a_single_video_is_named_by_its_title() {
        let mut d = row("a", "completed");
        d.title = "日本語 café".into();
        assert_eq!(completion_message(&d), "The download for \"日本語 café\" has completed successfully.");
        assert_eq!(
            failure_message(&d),
            "The download for \"日本語 café\" failed because yt-dlp exited unexpectedly. Please try again later."
        );
    }

    #[test]
    fn several_playlist_items_are_named_by_the_playlist() {
        let mut d = row("a", "completed");
        d.record.playlist_id = Some("yt_PL".into());
        d.record.playlist_indices = Some("1,2,3".into());
        d.playlist_title = Some("My List".into());
        assert_eq!(completion_message(&d), "The download for playlist \"My List\" has completed successfully.");
        d.record.playlist_indices = Some("4".into());
        assert_eq!(completion_message(&d), "The download for \"Title a\" has completed successfully.");
    }

    #[test]
    fn a_failed_start_is_explained() {
        assert_eq!(
            start_failure_message("yt-dlp failed to fetch video metadata"),
            "yt-dlp failed to fetch metadata. Please try again later."
        );
        assert_eq!(start_failure_message("boom"), "boom");
        assert_eq!(
            start_failure_message(""),
            "Something went wrong while starting the download. Please try again later."
        );
    }
}

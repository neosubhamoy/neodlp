//! What the library shows and does. It outlives the window.

use crate::state::{AppState, Page, ToastKind};
use gpui_kit::{App, Context};
use neodlp_core::downloader::manager::LogLevel;
use neodlp_core::downloader::repo::DownloadState;
use neodlp_core::logic::library::{display_name, is_ongoing};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Completed,
    Incomplete,
}

/// What a download is being asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Pause,
    Resume,
    /// The same as resuming, but after a failure.
    Retry,
    Cancel,
}

impl Action {
    fn failed(self) -> (&'static str, &'static str) {
        match self {
            Self::Pause => ("Failed to Pause Download", "pause"),
            Self::Resume => ("Failed to Resume Download", "resume"),
            Self::Retry => ("Failed to Restart Download", "restart"),
            Self::Cancel => ("Failed to Cancel Download", "cancel"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    /// In the program for its type.
    File,
    /// In the file manager.
    Folder,
}

#[derive(Debug, Default)]
pub struct Library {
    pub tab: Tab,
    /// Of the completed downloads, starting at 1. May be past the end after removing some.
    pub page: usize,
    /// By download id.
    busy: HashMap<String, Action>,
}

fn find(id: &str, cx: &App) -> Option<DownloadState> {
    let downloads = AppState::get(cx).downloads;
    Some(downloads.read(cx).get(id)?.state.clone())
}

impl Library {
    pub fn action(&self, id: &str) -> Option<Action> {
        self.busy.get(id).copied()
    }

    pub fn select_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.tab = tab;
        cx.notify();
    }

    pub fn select_page(&mut self, page: usize, cx: &mut Context<Self>) {
        self.page = page;
        cx.notify();
    }

    /// Does nothing while the download is still busy with something else.
    pub fn act(&mut self, id: &str, action: Action, cx: &mut Context<Self>) {
        let Some(download) = find(id, cx).filter(|_| !self.busy.contains_key(id)) else {
            return;
        };
        let backend = AppState::get(cx).backend;
        let answer = match action {
            Action::Pause => backend.pause_download(id),
            Action::Resume | Action::Retry => backend.resume_download(id),
            Action::Cancel => backend.cancel_download(id),
        };
        let id = id.to_owned();
        self.busy.insert(id.clone(), action);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let answer = answer.await;
            let _ = this.update(cx, |this, cx| {
                this.busy.remove(&id);
                cx.notify();
                let (app, name) = (AppState::get(cx), display_name(&download));
                match answer {
                    Err(e) => {
                        let (title, verb) = action.failed();
                        log::error!("{title}: {e}");
                        let text = format!(
                            "An error occurred while trying to {verb} the download for {name}."
                        );
                        app.toast(ToastKind::Error, title, text, cx);
                    }
                    Ok(()) if action == Action::Cancel => {
                        let text = format!("The download for {name} has been canceled.");
                        app.toast(ToastKind::Success, "Canceled Download", text, cx);
                    }
                    Ok(()) => {}
                }
            });
        })
        .detach();
    }

    /// Pauses everything that runs or waits to.
    pub fn stop_all(&mut self, cx: &mut Context<Self>) {
        let app = AppState::get(cx);
        let mut ongoing: Vec<_> = app
            .downloads
            .read(cx)
            .iter()
            .filter(|download| is_ongoing(download))
            .map(|download| download.state.clone())
            .collect();
        if ongoing.is_empty() {
            let text = "There are no ongoing downloads to stop.";
            app.toast(ToastKind::Info, "No ongoing downloads", text, cx);
            return;
        }
        // Otherwise a waiting one would start as soon as a running one stops.
        ongoing.sort_by_key(|download| download.record.download_status != "queued");
        for download in &ongoing {
            self.busy
                .insert(download.record.download_id.clone(), Action::Pause);
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            let mut failed = false;
            for download in ongoing {
                let id = &download.record.download_id;
                let result = app.backend.pause_download(id).await;
                let _ = this.update(cx, |this, cx| {
                    this.busy.remove(id);
                    cx.notify();
                    if let Err(e) = result {
                        log::error!("Could not pause {id}: {e}");
                        failed = true;
                        let text = format!(
                            "An error occurred while trying to stop the download for {}.",
                            display_name(&download)
                        );
                        app.toast(ToastKind::Error, "Failed to stop download", text, cx);
                    }
                });
            }
            if !failed {
                cx.update(|cx| {
                    let text = "All ongoing downloads have been stopped successfully.";
                    app.toast(ToastKind::Success, "Stopped ongoing downloads", text, cx);
                });
            }
        })
        .detach();
    }

    pub fn show(&mut self, id: &str, show: Show, cx: &mut Context<Self>) {
        let (verb, title, text) = match show {
            Show::File => (
                "open",
                "Opening file",
                "Opening the file with the default app.",
            ),
            Show::Folder => (
                "reveal",
                "Revealing file",
                "Revealing the file in the file manager.",
            ),
        };
        let path = find(id, cx).and_then(|download| download.record.filepath);
        let path = PathBuf::from(path.unwrap_or_default());
        let app = AppState::get(cx);
        let exists = app.backend.file_exists(&path);
        cx.spawn(async move |_, cx| {
            let exists = exists.await;
            cx.update(|cx| {
                if exists {
                    app.backend.show_file(&path, show, cx);
                    app.toast(ToastKind::Info, title, text, cx);
                } else {
                    let text = format!("The file you are trying to {verb} does not exist.");
                    app.toast(ToastKind::Info, "File unavailable", text, cx);
                }
            });
        })
        .detach();
    }

    /// Looks the download's address up again, on the downloader page.
    pub fn search(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(download) = find(id, cx) else { return };
        let app = AppState::get(cx);
        let url = download.url;
        let message = format!("Received search request from library for URL: {url}");
        app.log(LogLevel::Info, "NEODLP", message, cx);
        app.page.update(cx, |page, cx| {
            *page = Page::Downloader;
            cx.notify();
        });
        app.downloader.update(cx, |downloader, cx| {
            if !downloader.is_searching() {
                let playlist = download.record.playlist_id.is_some();
                let (title, what) = if playlist {
                    ("Initiating Playlist Search", "playlist")
                } else {
                    ("Initiating Video Search", "video")
                };
                let text = format!("Initiating search for the selected {what}.");
                app.toast(ToastKind::Info, title, text, cx);
            }
            downloader.request(&url, cx);
        });
    }

    pub fn remove(&mut self, id: &str, delete_files: bool, cx: &mut Context<Self>) {
        let Some(download) = find(id, cx) else { return };
        let app = AppState::get(cx);
        let delete_files = delete_files && download.record.filepath.is_some();
        let answer = app.backend.remove_download(id, delete_files);
        cx.spawn(async move |_, cx| {
            let answer = answer.await;
            let name = display_name(&download);
            let (verb, done) = if delete_files {
                ("delete", "Deleted")
            } else {
                ("remove", "Removed")
            };
            cx.update(|cx| match answer {
                Ok(()) => {
                    let title = format!("{done} from downloads");
                    let past = done.to_lowercase();
                    let text = format!("The download for {name} has been {past} successfully.");
                    app.toast(ToastKind::Success, title, text, cx);
                }
                Err(e) => {
                    log::error!("Could not {verb} the download: {e}");
                    let title = format!("Failed to {verb} download");
                    let text = format!(
                        "An error occurred while trying to {verb} the download for {name}."
                    );
                    app.toast(ToastKind::Error, title, text, cx);
                }
            });
        })
        .detach();
    }
}

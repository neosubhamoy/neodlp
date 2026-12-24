//! What the app knows while it runs. It lives as long as the app, not the window, so closing to
//! the tray loses nothing. Views observe the entities they show.

use crate::backend::Backend;
use crate::images::Images;
use gpui_kit::{App, AppContext as _, Entity, Global, SharedString};
use neodlp_core::downloader::manager::{LogLevel, ProgressEvent};
use neodlp_core::downloader::repo::DownloadState;
use neodlp_core::kv::KvPairs;
use neodlp_core::logic::events::{Download, Downloads, Finished};
use neodlp_core::settings::Settings;
use neodlp_core::tools::pot::PotStatus;
use neodlp_core::tools::ytdlp::Platform;
use neodlp_core::websocket::WsStatus;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::SystemTime;

/// Enough for a long session; without a limit, hours of progress lines would pile up in memory.
const MAX_LOG_LINES: usize = 5000;

/// What never changes while the app runs.
#[derive(Debug, Clone)]
pub struct Environment {
    pub platform: Platform,
    pub flatpak: bool,
    pub version: &'static str,
}

#[derive(Clone)]
pub struct AppState {
    pub backend: Rc<dyn Backend>,
    pub environment: Environment,
    pub downloads: Entity<DownloadList>,
    pub settings: Entity<SettingsState>,
    pub logs: Entity<Logs>,
    pub tools: Entity<Tools>,
    pub search: Entity<Search>,
    pub toasts: Entity<Toasts>,
    pub page: Entity<Page>,
    pub images: Entity<Images>,
}

impl Global for AppState {}

impl AppState {
    /// Creates the state and makes it reachable through [`AppState::get`].
    pub fn install(backend: Rc<dyn Backend>, environment: Environment, cx: &mut App) -> Self {
        let state = Self {
            backend,
            environment,
            downloads: cx.new(|_| DownloadList::default()),
            settings: cx.new(|_| SettingsState::default()),
            logs: cx.new(|_| Logs::default()),
            tools: cx.new(|_| Tools::default()),
            search: cx.new(|_| Search::default()),
            toasts: cx.new(|_| Toasts::default()),
            page: cx.new(|_| Page::default()),
            images: cx.new(|_| Images::default()),
        };
        cx.set_global(state.clone());
        state
    }

    pub fn get(cx: &App) -> Self {
        cx.global::<Self>().clone()
    }

    /// Adds a line to the log viewer and the log file.
    pub fn log(&self, level: LogLevel, source: &str, message: impl Into<String>, cx: &mut App) {
        let message = message.into();
        let file_level = match level {
            LogLevel::Info | LogLevel::Progress => log::Level::Info,
            LogLevel::Warning => log::Level::Warn,
            LogLevel::Error => log::Level::Error,
        };
        log::log!(target: "neodlp", file_level, "{source}: {message}");
        self.logs.update(cx, |logs, cx| {
            logs.push(level, source, message);
            cx.notify();
        });
    }

    pub fn toast(
        &self,
        kind: ToastKind,
        title: impl Into<SharedString>,
        description: impl Into<SharedString>,
        cx: &mut App,
    ) {
        let toast = Toast {
            kind,
            title: title.into(),
            description: description.into(),
        };
        self.toasts.update(cx, |toasts, cx| {
            toasts.0.push(toast);
            cx.notify();
        });
    }
}

/// The downloads, or nothing yet while they are being read.
#[derive(Debug, Default)]
pub struct DownloadList {
    loaded: Option<Downloads>,
    /// Changes reported while loading. The list being read may or may not contain them.
    early: Vec<Change>,
}

#[derive(Debug, Clone)]
pub enum Change {
    State(Box<DownloadState>),
    Progress(ProgressEvent),
    Removed(String),
}

impl DownloadList {
    pub fn is_loading(&self) -> bool {
        self.loaded.is_none()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Download> {
        self.loaded.iter().flat_map(Downloads::iter)
    }

    pub fn get(&self, id: &str) -> Option<&Download> {
        self.loaded.as_ref()?.get(id)
    }

    pub fn set_loaded(&mut self, downloads: Vec<DownloadState>) {
        self.loaded = Some(Downloads::new(downloads));
        for change in std::mem::take(&mut self.early) {
            self.apply(change);
        }
    }

    /// Returns how a download ended, if that is news.
    pub fn apply(&mut self, change: Change) -> Option<Finished> {
        let Some(downloads) = &mut self.loaded else {
            self.early.push(change);
            return None;
        };
        match change {
            Change::State(state) => return downloads.upsert(*state),
            Change::Progress(progress) => {
                downloads.apply_progress(&progress);
            }
            Change::Removed(id) => {
                downloads.remove(&id);
            }
        }
        None
    }
}

/// The saved settings; the defaults until they are loaded.
#[derive(Debug, Default)]
pub struct SettingsState {
    pub values: Settings,
    pub uses_defaults: bool,
    pub kv: KvPairs,
}

#[derive(Debug, Clone)]
pub struct LogLine {
    pub time: SystemTime,
    pub level: LogLevel,
    pub source: String,
    pub message: String,
}

/// This session's log, oldest first.
#[derive(Debug, Default)]
pub struct Logs(VecDeque<LogLine>);

impl Logs {
    fn push(&mut self, level: LogLevel, source: &str, message: String) {
        if self.0.len() == MAX_LOG_LINES {
            self.0.pop_front();
        }
        self.0.push_back(LogLine {
            time: SystemTime::now(),
            level,
            source: source.into(),
            message,
        });
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &LogLine> {
        self.0.iter()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

/// The helper programs and servers.
#[derive(Debug, Default)]
pub struct Tools {
    pub pot: PotStatus,
    /// Unknown until the server first reports.
    pub extension_server: Option<WsStatus>,
    pub ytdlp_version: Option<String>,
    pub updating_ytdlp: bool,
}

/// A search asked for from outside the downloader page: by the browser extension or the library.
#[derive(Debug, Default)]
pub struct Search {
    requested: Option<String>,
}

impl Search {
    pub fn request(&mut self, url: impl Into<String>) {
        self.requested = Some(url.into());
    }

    /// The downloader page takes the request and runs it.
    pub fn take_request(&mut self) -> Option<String> {
        self.requested.take()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Success,
    Error,
    Info,
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub kind: ToastKind,
    pub title: SharedString,
    pub description: SharedString,
}

/// Messages waiting to be shown in the window.
#[derive(Debug, Default)]
pub struct Toasts(Vec<Toast>);

impl Toasts {
    pub fn iter(&self) -> impl Iterator<Item = &Toast> {
        self.0.iter()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Downloader,
    Library,
    Settings,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_keeps_the_newest_lines() {
        let mut logs = Logs::default();
        for i in 0..MAX_LOG_LINES + 2 {
            logs.push(LogLevel::Info, "S", i.to_string());
        }
        assert_eq!(logs.iter().count(), MAX_LOG_LINES);
        assert_eq!(logs.iter().next().unwrap().message, "2");
        logs.clear();
        assert_eq!(logs.iter().count(), 0);
    }

    #[test]
    fn a_requested_search_is_run_once() {
        let mut search = Search::default();
        assert_eq!(search.take_request(), None);
        search.request("https://a.b");
        search.request("https://c.d");
        assert_eq!(search.take_request().as_deref(), Some("https://c.d"));
        assert_eq!(search.take_request(), None);
    }
}

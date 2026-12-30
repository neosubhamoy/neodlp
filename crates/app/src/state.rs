//! What the app knows while it runs. It lives as long as the app, not the window, so closing to
//! the tray loses nothing. Views observe the entities they show.

use crate::activity::{self, Activity};
use crate::announcements::{self, News};
use crate::backend::Backend;
use crate::connection::Connection;
use crate::frame::chosen::ChosenVideo;
use crate::images::Images;
use crate::pages::downloader::state::Downloader;
use crate::pages::library::state::Library;
use crate::pages::settings::state::SettingsView;
use crate::settings::SettingsState;
use crate::sponsored::{self, SponsoredContent};
use gpui_kit::{App, AppContext as _, Entity, Global, SharedString};
use neodlp_core::downloader::manager::{LogLevel, ProgressEvent};
use neodlp_core::downloader::repo::DownloadState;
use neodlp_core::integrations::{Access, Integration};
use neodlp_core::logic::events::{Download, Downloads, Finished};
use neodlp_core::logic::library::is_ongoing;
use neodlp_core::tools::pot::PotStatus;
use neodlp_core::tools::ytdlp::Platform;
use neodlp_core::updater::Release;
use neodlp_core::websocket::WsStatus;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::time::{Instant, SystemTime};

/// Enough for a long session; without a limit, hours of progress lines would pile up in memory.
const MAX_LOG_LINES: usize = 5000;
/// More than fit in the window.
const MAX_TOASTS: usize = 20;

/// What never changes while the app runs.
#[derive(Debug, Clone)]
pub struct Environment {
    pub platform: Platform,
    pub flatpak: bool,
    pub appimage: bool,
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
    pub downloader: Entity<Downloader>,
    pub chosen: Entity<ChosenVideo>,
    pub library: Entity<Library>,
    pub settings_view: Entity<SettingsView>,
    pub toasts: Entity<Toasts>,
    pub page: Entity<Page>,
    pub sidebar: Entity<Sidebar>,
    pub images: Entity<Images>,
    pub news: Entity<News>,
    pub sponsored: Entity<SponsoredContent>,
    pub activity: Entity<Activity>,
    pub connection: Entity<Connection>,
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
            downloader: cx.new(|_| Downloader::default()),
            chosen: cx.new(|_| ChosenVideo::default()),
            library: cx.new(|_| Library::default()),
            settings_view: cx.new(|_| SettingsView::default()),
            toasts: cx.new(|_| Toasts::default()),
            page: cx.new(|_| Page::default()),
            sidebar: cx.new(|_| Sidebar { open: true }),
            images: cx.new(|_| Images::default()),
            news: cx.new(|_| News::default()),
            sponsored: cx.new(|_| SponsoredContent::default()),
            activity: cx.new(|_| Activity::default()),
            connection: cx.new(|_| Connection::default()),
        };
        cx.set_global(state.clone());
        cx.observe(&state.settings, |_, cx| {
            announcements::follow_settings(cx);
            sponsored::follow_settings(cx);
            activity::follow_settings(cx);
        })
        .detach();
        state
    }

    pub fn get(cx: &App) -> Self {
        cx.global::<Self>().clone()
    }

    pub fn go_to(&self, page: Page, cx: &mut App) {
        self.page.update(cx, |current, cx| {
            *current = page;
            cx.notify();
        });
    }

    /// After a download was started, if the user wants to be taken there.
    pub fn show_queue_after_start(&self, cx: &mut App) {
        if self.settings.read(cx).values.open_queue_on_start {
            self.go_to(Page::Queue, cx);
        }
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
        let time = cx.background_executor().now();
        let toast = Toast {
            time,
            kind,
            title: title.into(),
            description: description.into(),
        };
        self.toasts.update(cx, |toasts, cx| {
            toasts.push(toast);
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

    /// How many are running or waiting to.
    pub fn ongoing(&self) -> usize {
        self.iter().filter(|download| is_ongoing(download)).count()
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

#[derive(Debug, Clone)]
pub struct LogLine {
    pub time: SystemTime,
    pub level: LogLevel,
    pub source: String,
    pub message: String,
}

/// This session's log, oldest first.
#[derive(Debug, Default)]
pub struct Logs {
    lines: VecDeque<LogLine>,
    /// How many lines were ever added, which tells a view how many are new to it.
    added: usize,
}

impl Logs {
    fn push(&mut self, level: LogLevel, source: &str, message: String) {
        if self.lines.len() == MAX_LOG_LINES {
            self.lines.pop_front();
        }
        self.added += 1;
        self.lines.push_back(LogLine {
            time: SystemTime::now(),
            level,
            source: source.into(),
            message,
        });
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &LogLine> {
        self.lines.iter()
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn added(&self) -> usize {
        self.added
    }

    /// Counted from the newest line.
    pub fn latest(&self, index: usize) -> Option<&LogLine> {
        self.lines.get(self.lines.len().checked_sub(index + 1)?)
    }

    pub fn clear(&mut self) {
        self.lines.clear();
    }
}

/// The helper programs and servers.
#[derive(Debug, Default)]
pub struct Tools {
    pub pot: PotStatus,
    /// Unknown until the server first reports.
    pub extension_server: Option<WsStatus>,
    /// The servers for other programs, as far as they have reported.
    pub integrations: HashMap<Integration, Access>,
    pub ytdlp_version: Option<String>,
    pub updating_ytdlp: bool,
    /// A newer version of the app.
    pub app_update: Option<Release>,
    /// Whether the user is reading what is new in it.
    pub reading_changelog: bool,
    /// How much of it was downloaded, in percent, while it is being installed.
    pub installing: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Success,
    Error,
    Info,
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub time: Instant,
    pub kind: ToastKind,
    pub title: SharedString,
    pub description: SharedString,
}

/// The latest messages for the user, oldest first. The window shows the ones it hasn't yet.
#[derive(Debug, Default)]
pub struct Toasts {
    latest: VecDeque<Toast>,
    added: usize,
}

impl Toasts {
    fn push(&mut self, toast: Toast) {
        if self.latest.len() == MAX_TOASTS {
            self.latest.pop_front();
        }
        self.added += 1;
        self.latest.push_back(toast);
    }

    pub fn iter(&self) -> impl Iterator<Item = &Toast> {
        self.latest.iter()
    }

    /// The toasts after the first `seen` ones, each with its number.
    pub fn since(&self, seen: usize) -> impl Iterator<Item = (usize, &Toast)> {
        let first = self.added - self.latest.len();
        (first..)
            .zip(&self.latest)
            .skip_while(move |(number, _)| *number < seen)
    }

    pub fn added(&self) -> usize {
        self.added
    }
}

/// Kept while the window is closed, but not across launches.
#[derive(Debug)]
pub struct Sidebar {
    pub open: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Downloader,
    /// What runs, waits, was paused or failed.
    Queue,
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
    fn the_log_knows_its_newest_lines_and_how_many_there_were() {
        let mut logs = Logs::default();
        for i in 0..3 {
            logs.push(LogLevel::Info, "S", i.to_string());
        }
        assert_eq!(logs.latest(0).unwrap().message, "2");
        assert_eq!(logs.latest(2).unwrap().message, "0");
        assert!(logs.latest(3).is_none());
        logs.clear();
        assert!(logs.latest(0).is_none());
        assert_eq!((logs.len(), logs.added()), (0, 3));
    }

    #[test]
    fn toasts_are_numbered_and_old_ones_forgotten() {
        let mut toasts = Toasts::default();
        for i in 0..MAX_TOASTS + 3 {
            toasts.push(Toast {
                time: Instant::now(),
                kind: ToastKind::Info,
                title: i.to_string().into(),
                description: "".into(),
            });
        }
        assert_eq!(toasts.iter().count(), MAX_TOASTS);
        let new: Vec<_> = toasts.since(MAX_TOASTS + 1).collect();
        assert_eq!(new.len(), 2);
        assert!(
            new.iter()
                .all(|(number, toast)| toast.title == number.to_string())
        );
        assert_eq!(toasts.since(0).next().unwrap().0, 3);
    }
}

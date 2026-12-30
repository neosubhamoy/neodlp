//! A backend that only records what it is asked to do.

use crate::backend::{Backend, Loaded, Reply};
use crate::pages::library::state::Show;
use crate::pages::settings::state::AppTab;
use crate::state::{AppState, Environment, Page};
use crate::window::MainWindow;
use futures::FutureExt;
use futures::channel::{mpsc::UnboundedSender, oneshot};
use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{App, Entity, TestAppContext, VisualTestContext};
use image::RgbaImage;
use neodlp_core::announcements::Announcement;
use neodlp_core::detect::Detected;
use neodlp_core::downloader::manager::{Paths, StartParams};
use neodlp_core::downloader::repo::{DownloadRecord, DownloadState};
use neodlp_core::integrations::Integration;
use neodlp_core::kv::KvPairs;
use neodlp_core::links::Browser;
use neodlp_core::logic::library::View;
use neodlp_core::logic::media::Media;
use neodlp_core::preview::player::{Feed, Player, PreviewError};
use neodlp_core::settings::Settings;
use neodlp_core::sponsored::{Event, Placement, Slot};
use neodlp_core::tools::ytdlp::{Platform, UpdateOutcome};
use neodlp_core::updater::Release;
use neodlp_core::updater::install::Next;
use neodlp_core::websocket::WsStatus;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::future::ready;
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub fn release(version: &str) -> Release {
    Release {
        version: version.into(),
        notes: "### New\n\n- A faster app".into(),
    }
}

pub struct FakeBackend {
    calls: RefCell<Vec<String>>,
    pub loaded: RefCell<Result<Loaded, String>>,
    pub update: RefCell<Result<UpdateOutcome, String>>,
    pub release: RefCell<Result<Option<Release>, String>>,
    pub installing: RefCell<Result<Next, String>>,
    /// Where the progress of installing goes.
    pub install_progress: RefCell<Option<UnboundedSender<f64>>>,
    pub hold_install: RefCell<Option<oneshot::Receiver<()>>>,
    pub registering: RefCell<Result<(), String>>,
    pub thumbnail: RefCell<Result<RgbaImage, String>>,
    pub metadata: RefCell<Result<Media, String>>,
    pub announcements: RefCell<Result<Vec<Announcement>, String>>,
    pub sponsored: RefCell<Result<Vec<Placement>, String>>,
    pub activity: RefCell<Result<String, String>>,
    pub connected: Cell<bool>,
    /// Whether a preview can be opened.
    pub previewing: RefCell<Result<(), PreviewError>>,
    /// Of the players so far, to show things with.
    pub feeds: RefCell<Vec<Arc<Feed>>>,
    /// What the players were told.
    pub played: Arc<Mutex<Vec<String>>>,
    pub hold_preview: RefCell<Option<oneshot::Receiver<()>>>,
    pub starting: RefCell<Result<String, String>>,
    /// What `start_download` was called with.
    pub started: RefCell<Vec<StartParams>>,
    /// To pausing, resuming, canceling and removing.
    pub answer: RefCell<Result<(), String>>,
    pub file_exists: Cell<bool>,
    /// Whether the settings can be saved.
    pub saving: RefCell<Result<(), String>>,
    pub resetting: RefCell<Result<(), String>>,
    pub cleaning: RefCell<Result<usize, String>>,
    /// The port of the extension server. An error also keeps the integrations from starting.
    pub extension: RefCell<Result<u16, String>>,
    /// What each save changed, such as `max_retries=9 theme="dark"`.
    saved: RefCell<Vec<String>>,
    pub hold_save: RefCell<Option<oneshot::Receiver<()>>>,
    pub hold_answer: RefCell<Option<oneshot::Receiver<()>>>,
    /// When set, loading or shutting down waits for it.
    pub hold_load: RefCell<Option<oneshot::Receiver<()>>>,
    pub hold_shutdown: RefCell<Option<oneshot::Receiver<()>>>,
    pub hold_thumbnail: RefCell<Option<oneshot::Receiver<()>>>,
    pub hold_metadata: RefCell<Option<oneshot::Receiver<()>>>,
    pub hold_start: RefCell<Option<oneshot::Receiver<()>>>,
}

impl FakeBackend {
    pub fn new(loaded: Loaded) -> Rc<Self> {
        Rc::new(Self {
            calls: RefCell::default(),
            loaded: RefCell::new(Ok(loaded)),
            update: RefCell::new(Ok(UpdateOutcome::Updated { elevated: false })),
            release: RefCell::new(Ok(None)),
            installing: RefCell::new(Ok(Next::Quit)),
            install_progress: RefCell::default(),
            hold_install: RefCell::default(),
            registering: RefCell::new(Ok(())),
            thumbnail: RefCell::new(Ok(RgbaImage::new(16, 9))),
            metadata: RefCell::new(Ok(Media::default())),
            announcements: RefCell::new(Ok(Vec::new())),
            sponsored: RefCell::new(Ok(Vec::new())),
            activity: RefCell::new(Err("offline".into())),
            connected: Cell::new(true),
            previewing: RefCell::new(Ok(())),
            feeds: RefCell::default(),
            played: Arc::default(),
            hold_preview: RefCell::default(),
            starting: RefCell::new(Ok("id".into())),
            started: RefCell::default(),
            answer: RefCell::new(Ok(())),
            file_exists: Cell::new(true),
            saving: RefCell::new(Ok(())),
            resetting: RefCell::new(Ok(())),
            cleaning: RefCell::new(Ok(2)),
            extension: RefCell::new(Ok(53511)),
            saved: RefCell::default(),
            hold_save: RefCell::default(),
            hold_answer: RefCell::default(),
            hold_metadata: RefCell::default(),
            hold_start: RefCell::default(),
            hold_load: RefCell::default(),
            hold_shutdown: RefCell::default(),
            hold_thumbnail: RefCell::default(),
        })
    }

    pub fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }

    pub fn saved(&self) -> Vec<String> {
        self.saved.borrow().clone()
    }

    fn asked(&self, call: String) -> Reply<Result<(), String>> {
        self.called(call);
        after(self.hold_answer.take(), self.answer.borrow().clone())
    }

    fn called(&self, call: impl Into<String>) {
        self.calls.borrow_mut().push(call.into());
    }
}

struct FakePlayer {
    feed: Arc<Feed>,
    told: Arc<Mutex<Vec<String>>>,
}

impl FakePlayer {
    fn told(&self, what: String) {
        self.told.lock().unwrap().push(what);
    }
}

impl Player for FakePlayer {
    fn feed(&self) -> Arc<Feed> {
        self.feed.clone()
    }

    fn set_paused(&self, paused: bool) {
        self.told(format!("paused={paused}"));
    }

    fn seek(&self, time: f64) {
        self.told(format!("seek {time}"));
    }

    fn set_volume(&self, volume: f64) {
        self.told(format!("volume={volume}"));
    }

    fn set_size(&self, width: u32, height: u32) {
        self.told(format!("size {width}x{height}"));
    }
}

impl Drop for FakePlayer {
    fn drop(&mut self) {
        self.told("stopped".into());
    }
}

fn after<T: Send + 'static>(hold: Option<oneshot::Receiver<()>>, value: T) -> Reply<T> {
    async move {
        if let Some(hold) = hold {
            let _ = hold.await;
        }
        value
    }
    .boxed()
}

impl Backend for FakeBackend {
    fn launch(&self) -> Reply<()> {
        self.called("launch");
        ready(()).boxed()
    }

    fn load(&self) -> Reply<Result<Loaded, String>> {
        self.called("load");
        after(self.hold_load.take(), self.loaded.borrow().clone())
    }

    fn set_download_dir(&self, chosen: &str) {
        self.called(format!("set_download_dir {chosen:?}"));
    }

    fn ytdlp_version(&self) -> Reply<Result<String, String>> {
        self.called("ytdlp_version");
        ready(Ok("2026.12.01".into())).boxed()
    }

    fn update_ytdlp(&self, channel: String) -> Reply<Result<UpdateOutcome, String>> {
        self.called(format!("update_ytdlp {channel}"));
        ready(self.update.borrow().clone()).boxed()
    }

    fn find_app_update(&self, current: &'static str) -> Reply<Result<Option<Release>, String>> {
        self.called(format!("find_app_update {current}"));
        ready(self.release.borrow().clone()).boxed()
    }

    fn install_app_update(&self, progress: UnboundedSender<f64>) -> Reply<Result<Next, String>> {
        self.called("install_app_update");
        *self.install_progress.borrow_mut() = Some(progress);
        after(self.hold_install.take(), self.installing.borrow().clone())
    }

    fn register(&self) -> Reply<Result<(), String>> {
        self.called("register");
        ready(self.registering.borrow().clone()).boxed()
    }

    fn update_kv(
        &self,
        change: Box<dyn FnOnce(&mut KvPairs) + Send>,
    ) -> Reply<Result<KvPairs, String>> {
        let mut kv = self
            .loaded
            .borrow()
            .as_ref()
            .map(|l| l.kv.clone())
            .unwrap_or_default();
        let accepted = kv.disclaimer_accepted;
        change(&mut kv);
        if kv.disclaimer_accepted != accepted {
            self.called("update_kv disclaimer");
        } else if !kv.closed_announcements.is_empty() {
            self.called(format!("update_kv closed={:?}", kv.closed_announcements));
        } else if kv.completed_view == View::default() {
            self.called(format!(
                "update_kv checked={} registered={:?}",
                kv.ytdlp_update_last_check.is_some(),
                kv.linux_registered_version
            ));
        } else {
            self.called(format!("update_kv view={:?}", kv.completed_view));
        }
        ready(Ok(kv)).boxed()
    }

    fn update_settings(
        &self,
        change: Box<dyn FnOnce(&mut Settings) + Send>,
    ) -> Reply<Result<Settings, String>> {
        if let Err(e) = &*self.saving.borrow() {
            return ready(Err(e.clone())).boxed();
        }
        let mut loaded = self.loaded.borrow_mut();
        let settings = &mut loaded.as_mut().expect("nothing is loaded").settings;
        let before = fields(settings);
        change(settings);
        let changed: Vec<_> = fields(settings)
            .into_iter()
            .filter(|(key, value)| before[key] != *value)
            .map(|(key, value)| format!("{key}={value}"))
            .collect();
        if !changed.is_empty() {
            self.saved.borrow_mut().push(changed.join(" "));
        }
        after(self.hold_save.take(), Ok(settings.clone()))
    }

    fn reset_settings(&self) -> Reply<Result<(), String>> {
        self.called("reset_settings");
        if let Ok(loaded) = &mut *self.loaded.borrow_mut() {
            loaded.settings = Settings::default();
        }
        ready(self.resetting.borrow().clone()).boxed()
    }

    fn sync_pot(&self) -> Reply<Result<(), String>> {
        self.asked("sync_pot".into())
    }

    fn start_extension_server(&self) -> Reply<Result<WsStatus, String>> {
        self.called("start_extension_server");
        let status = self.extension.borrow().clone().map(|port| WsStatus {
            running: true,
            port,
            enabled: true,
            supported: true,
            error: None,
        });
        after(self.hold_answer.take(), status)
    }

    fn stop_extension_server(&self) -> Reply<Result<(), String>> {
        self.asked("stop_extension_server".into())
    }

    fn set_extension_port(&self, port: u16) -> Reply<Result<(), String>> {
        self.asked(format!("set_extension_port {port}"))
    }

    fn start_integration(&self, integration: Integration) -> Reply<Result<WsStatus, String>> {
        self.called(format!("start_integration {integration:?}"));
        let status = self.extension.borrow().clone().map(|_| WsStatus {
            running: true,
            port: integration.default_port(),
            enabled: true,
            supported: true,
            error: None,
        });
        after(self.hold_answer.take(), status)
    }

    fn stop_integration(&self, integration: Integration) -> Reply<Result<(), String>> {
        self.asked(format!("stop_integration {integration:?}"))
    }

    fn set_integration_port(
        &self,
        integration: Integration,
        port: u16,
    ) -> Reply<Result<(), String>> {
        self.asked(format!("set_integration_port {integration:?} {port}"))
    }

    fn renew_token(&self, integration: Integration) -> Reply<Result<(), String>> {
        self.asked(format!("renew_token {integration:?}"))
    }

    fn download_paths(&self, chosen: &str) -> Paths {
        let chosen = Some(chosen).filter(|chosen| !chosen.is_empty());
        Paths {
            temp_dir: "/tmp/neodlp".into(),
            download_dir: chosen.unwrap_or("/home/me/Downloads/NeoDLP").into(),
        }
    }

    fn clean_temporary(&self) -> Reply<Result<usize, String>> {
        self.called("clean_temporary");
        ready(self.cleaning.borrow().clone()).boxed()
    }

    fn open_in(&self, browser: Browser, url: &str) -> Reply<Result<(), String>> {
        self.asked(format!("open_in {browser:?} {url}"))
    }

    fn thumbnail(&self, url: &str) -> Reply<Result<RgbaImage, String>> {
        self.called(format!("thumbnail {url}"));
        after(self.hold_thumbnail.take(), self.thumbnail.borrow().clone())
    }

    fn announcements(&self) -> Reply<Result<Vec<Announcement>, String>> {
        self.called("announcements");
        ready(self.announcements.borrow().clone()).boxed()
    }

    fn sponsored(&self) -> Reply<Result<Vec<Placement>, String>> {
        self.called("sponsored");
        ready(self.sponsored.borrow().clone()).boxed()
    }

    /// Asked for all the time, so it isn't among the calls.
    fn is_connected(&self) -> Reply<bool> {
        ready(self.connected.get()).boxed()
    }

    fn report_activity(&self, last: Option<&str>) -> Reply<Result<String, String>> {
        self.called(format!("report_activity {last:?}"));
        ready(self.activity.borrow().clone()).boxed()
    }

    fn report_sponsored(&self, id: &str, slot: Slot, event: Event) {
        self.called(format!("report_sponsored {id} {slot:?} {event:?}"));
    }

    fn fetch_metadata(&self, url: &str) -> Reply<Result<Media, String>> {
        self.called(format!("fetch_metadata {url}"));
        after(self.hold_metadata.take(), self.metadata.borrow().clone())
    }

    fn cancel_metadata_fetch(&self) {
        self.called("cancel_metadata_fetch");
    }

    fn preview(&self, media: &Media, fresh: bool) -> Reply<Result<Box<dyn Player>, PreviewError>> {
        let id = media.id.clone().unwrap_or_default();
        self.called(format!("preview {id} fresh={fresh}"));
        let player = self.previewing.borrow().clone().map(|()| {
            let feed = Arc::new(Feed::default());
            self.feeds.borrow_mut().push(feed.clone());
            let told = self.played.clone();
            Box::new(FakePlayer { feed, told }) as Box<dyn Player>
        });
        after(self.hold_preview.take(), player)
    }

    fn start_download(&self, params: StartParams) -> Reply<Result<String, String>> {
        self.called("start_download");
        self.started.borrow_mut().push(params);
        after(self.hold_start.take(), self.starting.borrow().clone())
    }

    fn pause_download(&self, id: &str) -> Reply<Result<(), String>> {
        self.asked(format!("pause_download {id}"))
    }

    fn resume_download(&self, id: &str) -> Reply<Result<(), String>> {
        self.asked(format!("resume_download {id}"))
    }

    fn cancel_download(&self, id: &str) -> Reply<Result<(), String>> {
        self.asked(format!("cancel_download {id}"))
    }

    fn remove_download(&self, id: &str, delete_files: bool) -> Reply<Result<(), String>> {
        self.asked(format!("remove_download {id} delete={delete_files}"))
    }

    fn file_exists(&self, _: &Path) -> Reply<bool> {
        ready(self.file_exists.get()).boxed()
    }

    fn show_file(&self, path: &Path, show: Show, _: &App) {
        self.called(format!("show {show:?} {}", path.display()));
    }

    fn detect(&self, url: &str) -> Reply<Result<Detected, String>> {
        self.called(format!("detect {url}"));
        let detected = self.detected("found").ok_or_else(|| "nothing".to_string());
        after(self.hold_metadata.take(), detected)
    }

    fn detected(&self, id: &str) -> Option<Detected> {
        let media = self.metadata.borrow().clone().ok()?;
        (id == "found" && media.has_results()).then(|| Detected {
            id: id.into(),
            media,
            json: Arc::new(json!({ "raw": true })),
        })
    }

    fn answer_extension(&self, _: u64, answer: String) {
        self.called(format!("answer_extension {answer}"));
    }

    fn shutdown(&self) -> Reply<()> {
        self.called("shutdown");
        after(self.hold_shutdown.take(), ())
    }

    fn shutdown_blocking(&self) {
        self.called("shutdown_blocking");
    }
}

fn fields(settings: &Settings) -> serde_json::Map<String, Value> {
    match serde_json::to_value(settings) {
        Ok(Value::Object(fields)) => fields,
        other => panic!("not an object: {other:?}"),
    }
}

/// A YouTube video with two audio streams, two without sound, one with both and subtitles.
pub fn video() -> Media {
    Media::from_json(&video_json("abc", "A video"))
}

/// A playlist of `count` such videos.
pub fn playlist(count: u32) -> Media {
    let entries: Vec<_> = (1..=count)
        .map(|index| {
            let mut entry = video_json(&format!("v{index}"), &format!("Video {index}"));
            entry["playlist_index"] = index.into();
            entry["playlist_title"] = "A playlist".into();
            entry["playlist_channel"] = "A channel".into();
            entry["n_entries"] = count.into();
            entry
        })
        .collect();
    Media::from_json(&json!({
        "_type": "playlist",
        "original_url": "https://youtube.com/playlist?list=abc",
        "webpage_url": "https://www.youtube.com/playlist?list=abc",
        "webpage_url_domain": "youtube.com",
        "entries": entries,
    }))
}

fn video_json(id: &str, title: &str) -> Value {
    let format = |id: &str, ext: &str, resolution: &str, vcodec: &str, acodec: &str, tbr: f64| {
        json!({
            "format_id": id, "format": id, "format_note": resolution, "ext": ext,
            "resolution": resolution, "vcodec": vcodec, "acodec": acodec, "tbr": tbr,
            "filesize_approx": tbr * 1000.0,
            "video_ext": if vcodec == "none" { "none" } else { ext },
            "audio_ext": if acodec == "none" { "none" } else { ext },
            "url": format!("https://example.com/{id}"), "protocol": "https",
        })
    };
    json!({
        "_type": "video", "id": id, "title": title, "channel": "A channel",
        "original_url": format!("https://youtube.com/watch?v={id}"),
        "webpage_url": format!("https://www.youtube.com/watch?v={id}"),
        "webpage_url_domain": "youtube.com", "extractor": "youtube", "duration": 100.4,
        "duration_string": "1:40", "view_count": 1200, "like_count": 34,
        "upload_date": "20251224", "resolution": "1920x1080", "tbr": 4000.0, "fps": 25.0,
        "dynamic_range": "HDR10",
        "subtitles": { "en": [{ "name": "English" }], "de": [{ "name": "German" }] },
        "automatic_captions": { "fr-orig": [{ "name": "French" }] },
        "requested_downloads": [
            format("137+140", "mp4", "1920x1080", "avc1", "mp4a", 4128.0)
        ],
        "formats": [
            format("140", "m4a", "audio only", "none", "mp4a", 128.0),
            format("251", "webm", "audio only", "none", "opus", 160.0),
            format("137", "mp4", "1920x1080", "avc1", "none", 4000.0),
            format("399", "webm", "1920x1080", "av01", "none", 3000.0),
            format("18", "mp4", "640x360", "avc1", "mp4a", 500.0),
        ],
    })
}

pub fn download(id: &str, status: &str) -> DownloadState {
    DownloadState {
        record: DownloadRecord {
            download_id: id.into(),
            download_status: status.into(),
            ..Default::default()
        },
        title: format!("Video {id}"),
        ..Default::default()
    }
}

impl Environment {
    pub fn test() -> Self {
        Self {
            platform: Platform::Linux,
            flatpak: false,
            appimage: false,
            version: "1.0.0",
        }
    }
}

/// The main window with everything loaded and nothing in it, over a [`FakeBackend`].
pub fn open_window(
    cx: &mut TestAppContext,
) -> (Entity<MainWindow>, AppState, &mut VisualTestContext) {
    let (window, app, _, cx) = open_window_with(FakeBackend::new(Loaded::default()), cx);
    (window, app, cx)
}

pub fn open_window_with(
    backend: Rc<FakeBackend>,
    cx: &mut TestAppContext,
) -> (
    Entity<MainWindow>,
    AppState,
    Rc<FakeBackend>,
    &mut VisualTestContext,
) {
    open_window_in(Environment::test(), backend, cx)
}

pub fn open_window_in(
    environment: Environment,
    backend: Rc<FakeBackend>,
    cx: &mut TestAppContext,
) -> (
    Entity<MainWindow>,
    AppState,
    Rc<FakeBackend>,
    &mut VisualTestContext,
) {
    let app = cx.update(|cx| {
        let app = AppState::install(backend.clone(), environment, cx);
        crate::theme::install(cx);
        crate::window::bind_keys(cx);
        app
    });
    let (window, cx) = cx.add_window_view(MainWindow::new);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1080.), gpui_kit::px(680.)));
    settle(cx);
    (window, app, backend, cx)
}

/// Lets background work and animations finish, and draws the result.
pub fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(400));
        cx.update(|window, cx| window.render_frame(cx));
    }
}

/// A window high enough to see all of what a search for `media` shows.
pub fn open_found(
    media: Media,
    cx: &mut TestAppContext,
) -> (AppState, Rc<FakeBackend>, &mut VisualTestContext) {
    let backend = FakeBackend::new(Loaded::default());
    *backend.metadata.borrow_mut() = Ok(media);
    let (_, app, backend, cx) = open_window_with(backend, cx);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(2000.)));
    cx.update(|_, cx| {
        app.downloader.update(cx, |downloader, cx| {
            downloader.request("https://example.com/v", cx)
        })
    });
    settle(cx);
    (app, backend, cx)
}

/// The page with the unfinished ones of these downloads, in a window high enough to see them.
pub fn open_queue(
    downloads: Vec<DownloadState>,
    cx: &mut TestAppContext,
) -> (AppState, Rc<FakeBackend>, &mut VisualTestContext) {
    open_library(Page::Queue, downloads, cx)
}

/// The same with the finished ones.
pub fn open_completed(
    downloads: Vec<DownloadState>,
    cx: &mut TestAppContext,
) -> (AppState, Rc<FakeBackend>, &mut VisualTestContext) {
    open_library(Page::Library, downloads, cx)
}

fn open_library(
    page_to_open: Page,
    downloads: Vec<DownloadState>,
    cx: &mut TestAppContext,
) -> (AppState, Rc<FakeBackend>, &mut VisualTestContext) {
    let (_, app, backend, cx) = open_window_with(FakeBackend::new(Loaded::default()), cx);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(2000.)));
    cx.update(|_, cx| {
        app.downloads.update(cx, |list, cx| {
            list.set_loaded(downloads);
            cx.notify();
        });
        app.page.update(cx, |page, cx| {
            *page = page_to_open;
            cx.notify();
        });
    });
    settle(cx);
    (app, backend, cx)
}

/// The settings page showing `tab`, in a window high enough to see all of it.
pub fn open_settings(
    settings: Settings,
    tab: AppTab,
    cx: &mut TestAppContext,
) -> (AppState, Rc<FakeBackend>, &mut VisualTestContext) {
    open_settings_in(Environment::test(), settings, tab, cx)
}

pub fn open_settings_in(
    environment: Environment,
    settings: Settings,
    tab: AppTab,
    cx: &mut TestAppContext,
) -> (AppState, Rc<FakeBackend>, &mut VisualTestContext) {
    let backend = FakeBackend::new(Loaded {
        settings: settings.clone(),
        kv: accepted(),
        ..Default::default()
    });
    let (_, app, backend, cx) = open_window_in(environment, backend, cx);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(2000.)));
    cx.update(|_, cx| {
        app.settings.update(cx, |state, cx| {
            state.set_loaded(settings, false, accepted());
            cx.notify();
        });
        crate::pages::settings::state::show(|view| view.app_tab = tab, cx);
        app.page.update(cx, |page, cx| {
            *page = Page::Settings;
            cx.notify();
        });
    });
    settle(cx);
    (app, backend, cx)
}

/// Without the dialog of the first start.
pub fn accepted() -> KvPairs {
    KvPairs {
        disclaimer_accepted: true,
        ..Default::default()
    }
}

pub fn click(id: &'static str, cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.click(id, cx));
    settle(cx);
}

/// Replaces the text of the field with this accessible name.
pub fn type_over(name: &str, text: &str, cx: &mut VisualTestContext) {
    let field = cx.update(|window, _| window.find_by_label(name).bounds());
    cx.simulate_click(field.center(), Default::default());
    settle(cx);
    cx.simulate_keystrokes("secondary-a backspace");
    cx.simulate_input(text);
    settle(cx);
}

/// The titles of the toasts so far.
pub fn toasts(app: &AppState, cx: &mut VisualTestContext) -> Vec<String> {
    cx.update(|_, cx| {
        let toasts = app.toasts.read(cx);
        toasts.iter().map(|toast| toast.title.to_string()).collect()
    })
}

//! A backend that only records what it is asked to do.

use crate::backend::{Backend, Loaded, Reply};
use crate::state::{AppState, Environment};
use crate::window::MainWindow;
use futures::FutureExt;
use futures::channel::oneshot;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use image::RgbaImage;
use neodlp_core::downloader::repo::{DownloadRecord, DownloadState};
use neodlp_core::kv::KvPairs;
use neodlp_core::tools::ytdlp::{Platform, UpdateOutcome};
use std::cell::RefCell;
use std::future::ready;
use std::rc::Rc;
use std::time::Duration;

pub struct FakeBackend {
    calls: RefCell<Vec<String>>,
    pub loaded: RefCell<Result<Loaded, String>>,
    pub update: RefCell<Result<UpdateOutcome, String>>,
    pub registering: RefCell<Result<(), String>>,
    pub thumbnail: RefCell<Result<RgbaImage, String>>,
    /// When set, loading or shutting down waits for it.
    pub hold_load: RefCell<Option<oneshot::Receiver<()>>>,
    pub hold_shutdown: RefCell<Option<oneshot::Receiver<()>>>,
    pub hold_thumbnail: RefCell<Option<oneshot::Receiver<()>>>,
}

impl FakeBackend {
    pub fn new(loaded: Loaded) -> Rc<Self> {
        Rc::new(Self {
            calls: RefCell::default(),
            loaded: RefCell::new(Ok(loaded)),
            update: RefCell::new(Ok(UpdateOutcome::Updated { elevated: false })),
            registering: RefCell::new(Ok(())),
            thumbnail: RefCell::new(Ok(RgbaImage::new(16, 9))),
            hold_load: RefCell::default(),
            hold_shutdown: RefCell::default(),
            hold_thumbnail: RefCell::default(),
        })
    }

    pub fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }

    fn called(&self, call: impl Into<String>) {
        self.calls.borrow_mut().push(call.into());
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
        change(&mut kv);
        self.called(format!(
            "update_kv checked={} registered={:?}",
            kv.ytdlp_update_last_check.is_some(),
            kv.linux_registered_version
        ));
        ready(Ok(kv)).boxed()
    }

    fn thumbnail(&self, url: &str) -> Reply<Result<RgbaImage, String>> {
        self.called(format!("thumbnail {url}"));
        after(self.hold_thumbnail.take(), self.thumbnail.borrow().clone())
    }

    fn answer_extension(&self, answer: String) {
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
    let app = cx.update(|cx| {
        let app = AppState::install(backend.clone(), Environment::test(), cx);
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

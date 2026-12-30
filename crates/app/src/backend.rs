//! What the UI asks of `neodlp-core`. Tests replace it with a fake, so they need no database, no
//! network and no yt-dlp.

use crate::pages::library::state::Show;
use futures::FutureExt;
use futures::channel::mpsc::UnboundedSender;
use futures::future::BoxFuture;
use gpui_kit::App;
use image::RgbaImage;
use neodlp_core::activity::Activity;
use neodlp_core::announcements::{Announcement, Announcements};
use neodlp_core::app::Core;
use neodlp_core::detect::Detected;
use neodlp_core::downloader::files::move_partial;
use neodlp_core::downloader::manager::{MetadataParams, Paths, StartParams};
use neodlp_core::downloader::repo::DownloadState;
use neodlp_core::images::Thumbnails;
use neodlp_core::integrations::Integration;
use neodlp_core::kv::KvPairs;
use neodlp_core::links::{self, Browser};
use neodlp_core::logic::media::Media;
use neodlp_core::logic::startup::{download_paths, partial_dir};
use neodlp_core::network;
use neodlp_core::paths::AppPaths;
use neodlp_core::preview::player::{Player, PreviewError};
use neodlp_core::settings::Settings;
use neodlp_core::sponsored::{Event, Placement, Slot, Sponsored};
use neodlp_core::tools::ytdlp::{Platform, UpdateOutcome};
use neodlp_core::updater::install::Next;
use neodlp_core::updater::manifest::Package;
use neodlp_core::updater::{Release, Updater};
use neodlp_core::websocket::WsStatus;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::runtime::Handle;

/// Work that already runs in the background; it can be awaited from the UI thread.
pub type Reply<T> = BoxFuture<'static, T>;

/// Stopping yt-dlp normally takes a moment; never let it keep the app from quitting.
const SHUTDOWN_LIMIT: Duration = Duration::from_secs(10);
/// The system is already ending the app and may lose patience.
const BLOCKING_SHUTDOWN_LIMIT: Duration = Duration::from_secs(3);

/// Everything read from the database at launch.
#[derive(Debug, Clone, Default)]
pub struct Loaded {
    pub settings: Settings,
    pub uses_defaults: bool,
    pub kv: KvPairs,
    pub downloads: Vec<DownloadState>,
}

pub trait Backend: 'static {
    /// Recovers interrupted downloads and starts the servers that should run.
    fn launch(&self) -> Reply<()>;
    fn load(&self) -> Reply<Result<Loaded, String>>;
    /// Nothing is downloaded before this. `chosen` is empty for the default folder.
    fn set_download_dir(&self, chosen: &str);
    fn ytdlp_version(&self) -> Reply<Result<String, String>>;
    /// Fails only when an update is already running.
    fn update_ytdlp(&self, channel: String) -> Reply<Result<UpdateOutcome, String>>;
    /// Looks for a release of NeoDLP newer than `current`.
    fn find_app_update(&self, current: &'static str) -> Reply<Result<Option<Release>, String>>;
    /// Downloads and installs what was found. `progress` gets percentages.
    fn install_app_update(&self, progress: UnboundedSender<f64>) -> Reply<Result<Next, String>>;
    /// Copies the integration files into place (macOS and Linux).
    fn register(&self) -> Reply<Result<(), String>>;
    fn update_kv(
        &self,
        change: Box<dyn FnOnce(&mut KvPairs) + Send>,
    ) -> Reply<Result<KvPairs, String>>;
    /// Returns all the settings as they are saved now.
    fn update_settings(
        &self,
        change: Box<dyn FnOnce(&mut Settings) + Send>,
    ) -> Reply<Result<Settings, String>>;
    /// Also puts the servers back to how they are by default.
    fn reset_settings(&self) -> Reply<Result<(), String>>;
    /// Starts, stops or restarts the PO-token server to match the saved settings.
    fn sync_pot(&self) -> Reply<Result<(), String>>;
    /// The server the browser extension connects to.
    fn start_extension_server(&self) -> Reply<Result<WsStatus, String>>;
    fn stop_extension_server(&self) -> Reply<Result<(), String>>;
    fn set_extension_port(&self, port: u16) -> Reply<Result<(), String>>;
    /// The servers for other programs.
    fn start_integration(&self, integration: Integration) -> Reply<Result<WsStatus, String>>;
    fn stop_integration(&self, integration: Integration) -> Reply<Result<(), String>>;
    fn set_integration_port(
        &self,
        integration: Integration,
        port: u16,
    ) -> Reply<Result<(), String>>;
    /// The old token no longer works then.
    fn renew_token(&self, integration: Integration) -> Reply<Result<(), String>>;
    /// Where downloads go if `chosen` is the `download_dir` setting.
    fn download_paths(&self, chosen: &str) -> Paths;
    /// Deletes partial files and returns how many there were. Refuses while something downloads.
    fn clean_temporary(&self) -> Reply<Result<usize, String>>;
    fn open_in(&self, browser: Browser, url: &str) -> Reply<Result<(), String>>;
    /// Downloads a picture, or reads it from the cache.
    fn thumbnail(&self, url: &str) -> Reply<Result<RgbaImage, String>>;
    /// Asks the website for announcements.
    fn announcements(&self) -> Reply<Result<Vec<Announcement>, String>>;
    /// Asks the website for sponsored content.
    fn sponsored(&self) -> Reply<Result<Vec<Placement>, String>>;
    /// Counts that a placement was shown or clicked.
    fn report_sponsored(&self, id: &str, slot: Slot, event: Event);
    /// Lets the website count this app, which was counted `last` on that day. Returns the new day.
    fn report_activity(&self, last: Option<&str>) -> Reply<Result<String, String>>;
    /// Whether the computer is connected to a network.
    fn is_connected(&self) -> Reply<bool>;
    /// Looks up what a URL has to offer. The answer to a cancelled one is of no use.
    fn fetch_metadata(&self, url: &str) -> Reply<Result<Media, String>>;
    fn cancel_metadata_fetch(&self);
    /// Plays a video. `fresh` asks for its streams again instead of using those in `media`.
    fn preview(&self, media: &Media, fresh: bool) -> Reply<Result<Box<dyn Player>, PreviewError>>;
    /// Starts a download or queues it, and returns its id.
    fn start_download(&self, params: StartParams) -> Reply<Result<String, String>>;
    fn pause_download(&self, id: &str) -> Reply<Result<(), String>>;
    /// Also starts a failed one again.
    fn resume_download(&self, id: &str) -> Reply<Result<(), String>>;
    fn cancel_download(&self, id: &str) -> Reply<Result<(), String>>;
    /// Takes a finished download off the list. It stays if its files can't be deleted.
    fn remove_download(&self, id: &str, delete_files: bool) -> Reply<Result<(), String>>;
    fn file_exists(&self, path: &Path) -> Reply<bool>;
    /// Passes the file on to another program. GPUI's platform for tests can't do that.
    fn show_file(&self, path: &Path, show: Show, cx: &App) {
        match show {
            Show::File => cx.open_with_system(path),
            Show::Folder => cx.reveal_path(path),
        }
    }
    /// Looks up the video of a page that the browser shows.
    fn detect(&self, url: &str) -> Reply<Result<Detected, String>>;
    /// One that `detect` has found not long ago.
    fn detected(&self, id: &str) -> Option<Detected>;
    fn answer_extension(&self, request: u64, answer: String);
    /// Pauses the downloads and ends the helper processes.
    fn shutdown(&self) -> Reply<()>;
    /// The same, for when the system ends the app and there is no time to come back.
    fn shutdown_blocking(&self);
}

pub struct CoreBackend {
    core: Core,
    runtime: Handle,
    downloads_dir: PathBuf,
    thumbnails: Thumbnails,
    announcements: Announcements,
    sponsored: Sponsored,
    activity: Activity,
    updater: Arc<Updater>,
}

impl CoreBackend {
    pub fn new(core: Core, runtime: Handle, paths: &AppPaths, package: Option<Package>) -> Self {
        Self {
            core,
            runtime,
            downloads_dir: paths.downloads_dir.clone(),
            thumbnails: Thumbnails::new(&paths.cache_dir),
            announcements: Announcements::default(),
            sponsored: Sponsored::default(),
            activity: Activity::default(),
            updater: Arc::new(Updater::new(package)),
        }
    }

    /// Runs `work` on the runtime whether or not anyone waits for it.
    fn run<T: Send + 'static>(&self, work: impl Future<Output = T> + Send + 'static) -> Reply<T> {
        let task = self.runtime.spawn(work);
        // The runtime outlives the UI and tasks are never cancelled, so this only fails on a panic.
        async move { task.await.expect("a background task panicked") }.boxed()
    }
}

impl Backend for CoreBackend {
    fn launch(&self) -> Reply<()> {
        let core = self.core.clone();
        self.run(async move { core.launch().await })
    }

    fn load(&self) -> Reply<Result<Loaded, String>> {
        let core = self.core.clone();
        let new = PathBuf::from(self.download_paths("").temp_dir);
        self.run(async move {
            // Nothing is downloaded yet. Earlier versions kept unfinished files there.
            if cfg!(target_os = "linux") {
                let moving = move || move_partial(&partial_dir(&std::env::temp_dir()), &new);
                match tokio::task::spawn_blocking(moving).await {
                    Ok(Ok(0)) => {}
                    Ok(Ok(count)) => {
                        log::info!("Moved {count} unfinished file(s) out of the temporary folder")
                    }
                    Ok(Err(e)) => log::warn!("Could not move all unfinished downloads: {e}"),
                    Err(e) => log::warn!("Could not move unfinished downloads: {e}"),
                }
            }
            let text = |e: &dyn std::fmt::Display| e.to_string();
            Ok(Loaded {
                settings: core.settings.load().await.map_err(|e| text(&e))?,
                uses_defaults: core.settings.is_empty().await.map_err(|e| text(&e))?,
                kv: core.kv.load().await.map_err(|e| text(&e))?,
                downloads: core.downloads.list_states().await?,
            })
        })
    }

    fn download_paths(&self, chosen: &str) -> Paths {
        let temp = (!cfg!(target_os = "linux")).then(std::env::temp_dir);
        download_paths(chosen, &self.downloads_dir, temp.as_deref())
    }

    fn set_download_dir(&self, chosen: &str) {
        let paths = self.download_paths(chosen);
        // Starts waiting downloads, which needs the runtime.
        let _guard = self.runtime.enter();
        self.core.downloads.set_paths(paths);
    }

    fn ytdlp_version(&self) -> Reply<Result<String, String>> {
        let core = self.core.clone();
        self.run(async move { core.ytdlp.version().await })
    }

    fn update_ytdlp(&self, channel: String) -> Reply<Result<UpdateOutcome, String>> {
        let core = self.core.clone();
        self.run(async move { core.ytdlp.update(&channel).await })
    }

    fn find_app_update(&self, current: &'static str) -> Reply<Result<Option<Release>, String>> {
        let updater = self.updater.clone();
        self.run(async move { updater.find(current).await })
    }

    fn install_app_update(&self, progress: UnboundedSender<f64>) -> Reply<Result<Next, String>> {
        let (core, updater) = (self.core.clone(), self.updater.clone());
        self.run(async move {
            let tell = |percent| {
                let _ = progress.unbounded_send(percent);
            };
            core.install_update(&updater, tell).await
        })
    }

    fn register(&self) -> Reply<Result<(), String>> {
        let core = self.core.clone();
        self.run(async move {
            match Platform::current() {
                Platform::Linux => core.register_linux().await,
                Platform::MacOs => core.register_macos().await,
                Platform::Windows => Ok(()),
            }
        })
    }

    fn update_kv(
        &self,
        change: Box<dyn FnOnce(&mut KvPairs) + Send>,
    ) -> Reply<Result<KvPairs, String>> {
        let core = self.core.clone();
        self.run(async move { core.kv.update(change).await.map_err(|e| e.to_string()) })
    }

    fn update_settings(
        &self,
        change: Box<dyn FnOnce(&mut Settings) + Send>,
    ) -> Reply<Result<Settings, String>> {
        let core = self.core.clone();
        self.run(async move {
            let settings = core.settings.update(change).await;
            settings.map_err(|e| e.to_string())
        })
    }

    fn reset_settings(&self) -> Reply<Result<(), String>> {
        let core = self.core.clone();
        self.run(async move { core.reset_settings().await })
    }

    fn sync_pot(&self) -> Reply<Result<(), String>> {
        let core = self.core.clone();
        self.run(async move { core.sync_pot().await })
    }

    fn start_extension_server(&self) -> Reply<Result<WsStatus, String>> {
        let core = self.core.clone();
        self.run(async move { core.extension.start().await })
    }

    fn stop_extension_server(&self) -> Reply<Result<(), String>> {
        let core = self.core.clone();
        self.run(async move { core.extension.stop().await.map(|_| ()) })
    }

    fn set_extension_port(&self, port: u16) -> Reply<Result<(), String>> {
        let core = self.core.clone();
        self.run(async move { core.extension.set_port(port).await.map(|_| ()) })
    }

    fn start_integration(&self, integration: Integration) -> Reply<Result<WsStatus, String>> {
        let core = self.core.clone();
        self.run(async move { core.integrations.start(integration).await })
    }

    fn stop_integration(&self, integration: Integration) -> Reply<Result<(), String>> {
        let core = self.core.clone();
        self.run(async move { core.integrations.stop(integration).await })
    }

    fn set_integration_port(
        &self,
        integration: Integration,
        port: u16,
    ) -> Reply<Result<(), String>> {
        let core = self.core.clone();
        self.run(async move { core.integrations.set_port(integration, port).await })
    }

    fn renew_token(&self, integration: Integration) -> Reply<Result<(), String>> {
        let core = self.core.clone();
        self.run(async move { core.integrations.renew_token(integration).await })
    }

    fn clean_temporary(&self) -> Reply<Result<usize, String>> {
        let core = self.core.clone();
        self.run(async move { core.downloads.clean_temporary().await })
    }

    fn open_in(&self, browser: Browser, url: &str) -> Reply<Result<(), String>> {
        let url = url.to_owned();
        self.run(async move {
            let opening = tokio::task::spawn_blocking(move || links::open_in(browser, &url));
            let opened = opening.await.map_err(|e| e.to_string())?;
            opened.map_err(|e| e.to_string())
        })
    }

    fn thumbnail(&self, url: &str) -> Reply<Result<RgbaImage, String>> {
        let (thumbnails, url) = (self.thumbnails.clone(), url.to_owned());
        self.run(async move { thumbnails.get(&url).await })
    }

    fn announcements(&self) -> Reply<Result<Vec<Announcement>, String>> {
        let announcements = self.announcements.clone();
        self.run(async move { announcements.fetch().await })
    }

    fn sponsored(&self) -> Reply<Result<Vec<Placement>, String>> {
        let sponsored = self.sponsored.clone();
        self.run(async move { sponsored.fetch().await })
    }

    fn report_sponsored(&self, id: &str, slot: Slot, event: Event) {
        let (sponsored, id) = (self.sponsored.clone(), id.to_owned());
        self.runtime.spawn(async move {
            if let Err(e) = sponsored.report(&id, slot, event).await {
                log::debug!("Could not count sponsored content: {e}");
            }
        });
    }

    fn is_connected(&self) -> Reply<bool> {
        self.run(async { network::is_connected() })
    }

    fn report_activity(&self, last: Option<&str>) -> Reply<Result<String, String>> {
        let (activity, last) = (self.activity.clone(), last.map(str::to_owned));
        self.run(async move { activity.report(last.as_deref()).await })
    }

    fn fetch_metadata(&self, url: &str) -> Reply<Result<Media, String>> {
        let (core, url) = (self.core.clone(), url.to_owned());
        self.run(async move {
            let params = MetadataParams {
                url,
                ..Default::default()
            };
            let json = core.downloads.fetch_video_metadata(params).await?;
            Ok(Media::from_json(&json))
        })
    }

    fn cancel_metadata_fetch(&self) {
        let core = self.core.clone();
        self.runtime
            .spawn(async move { core.downloads.cancel_metadata_fetch() });
    }

    fn preview(&self, media: &Media, fresh: bool) -> Reply<Result<Box<dyn Player>, PreviewError>> {
        let (core, media) = (self.core.clone(), media.clone());
        self.run(async move { core.preview(media, fresh).await })
    }

    fn start_download(&self, params: StartParams) -> Reply<Result<String, String>> {
        let core = self.core.clone();
        self.run(async move { core.downloads.start_download(params).await })
    }

    fn pause_download(&self, id: &str) -> Reply<Result<(), String>> {
        let (core, id) = (self.core.clone(), id.to_owned());
        self.run(async move { core.downloads.pause_download(&id).await })
    }

    fn resume_download(&self, id: &str) -> Reply<Result<(), String>> {
        let (core, id) = (self.core.clone(), id.to_owned());
        self.run(async move { core.downloads.resume_download(&id).await })
    }

    fn cancel_download(&self, id: &str) -> Reply<Result<(), String>> {
        let (core, id) = (self.core.clone(), id.to_owned());
        self.run(async move { core.downloads.cancel_download(&id).await })
    }

    fn remove_download(&self, id: &str, delete_files: bool) -> Reply<Result<(), String>> {
        let (core, id) = (self.core.clone(), id.to_owned());
        self.run(async move { core.downloads.remove_download(&id, delete_files).await })
    }

    fn file_exists(&self, path: &Path) -> Reply<bool> {
        let path = path.to_owned();
        self.run(async move { tokio::fs::try_exists(path).await.unwrap_or(false) })
    }

    fn detect(&self, url: &str) -> Reply<Result<Detected, String>> {
        let (core, url) = (self.core.clone(), url.to_owned());
        self.run(async move { core.detect(&url).await })
    }

    fn detected(&self, id: &str) -> Option<Detected> {
        self.core.detected(id)
    }

    fn answer_extension(&self, request: u64, answer: String) {
        let core = self.core.clone();
        self.runtime
            .spawn(async move { core.extension.answer(request, answer).await });
    }

    fn shutdown(&self) -> Reply<()> {
        let core = self.core.clone();
        self.run(async move {
            if tokio::time::timeout(SHUTDOWN_LIMIT, core.shutdown())
                .await
                .is_err()
            {
                log::warn!("Quitting although some downloads didn't stop in time");
                core.pot.shutdown();
            }
        })
    }

    fn shutdown_blocking(&self) {
        let core = self.core.clone();
        self.runtime.block_on(async move {
            let _ = tokio::time::timeout(BLOCKING_SHUTDOWN_LIMIT, core.shutdown()).await;
            core.pot.shutdown();
        });
    }
}

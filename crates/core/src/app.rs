//! Everything the running app needs, wired together. A front end builds one [`Core`], reads
//! [`CoreEvent`](crate::events::CoreEvent)s from the receiver and calls the parts directly.

use crate::detect::{Detected, Detector};
use crate::downloader::manager::Manager;
use crate::downloader::manager::StartParams;
use crate::downloader::repo::DownloadState;
use crate::downloader::repo::Repo;
use crate::downloader::runner::SidecarRunner;
use crate::events::{channel, EventReceiver, EventSender};
use crate::extension::Extension;
use crate::integrations::service::{Operations, Service};
use crate::integrations::Integrations;
use crate::kv::{self, KvPairs};
use crate::migrations::migrate;
use crate::logic::media::Media;
use crate::settings::{self, DownloadSettings, Settings};
use crate::sidecar::{mpv_libraries, Launcher};
use crate::preview::{player::{Player, PreviewError}, source::Source, Previews};
use crate::stored::Store;
use crate::tools::pot::{self, PotServer};
use crate::tools::register::{copy_files, linux_files, linux_resource_dir, macos_files};
use crate::tools::ytdlp::{Platform, UpdaterConfig, YtDlp};
use crate::updater::{install::Next, Updater};
use futures_util::future::BoxFuture;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

pub struct CorePaths {
    /// Holds `database.db`.
    pub config_dir: PathBuf,
    pub resource_dir: PathBuf,
    pub home_dir: PathBuf,
    pub cache_dir: PathBuf,
    /// `msghost-config.json`, shared with the native-messaging host.
    pub extension_config: PathBuf,
}

fn pool_options() -> SqlitePoolOptions {
    SqlitePoolOptions::new().max_connections(4)
}

fn connect_options(config_dir: &Path) -> SqliteConnectOptions {
    SqliteConnectOptions::new()
        .filename(config_dir.join("database.db"))
        .busy_timeout(Duration::from_secs(5))
}

/// Opens the database without touching it yet, for a front end that migrates it itself.
pub fn lazy_database(config_dir: &Path) -> SqlitePool {
    pool_options().connect_lazy_with(connect_options(config_dir))
}

/// Opens the database, creating and migrating it as needed.
pub async fn open_database(config_dir: &Path) -> Result<SqlitePool, String> {
    std::fs::create_dir_all(config_dir)
        .map_err(|e| format!("Could not create {}: {e}", config_dir.display()))?;
    let pool = pool_options()
        .connect_with(connect_options(config_dir).create_if_missing(true))
        .await
        .map_err(|e| format!("Could not open the database: {e}"))?;
    migrate(&pool).await.map_err(|e| format!("Could not update the database: {e}"))?;
    Ok(pool)
}

#[derive(Clone)]
pub struct Core {
    pub downloads: Manager<SidecarRunner, EventSender>,
    pub pot: PotServer<SidecarRunner, EventSender>,
    pub ytdlp: YtDlp<SidecarRunner, EventSender>,
    pub extension: Extension,
    pub integrations: Integrations,
    pub repo: Repo,
    pub settings: Store<Settings>,
    pub kv: Store<KvPairs>,
    resource_dir: PathBuf,
    home_dir: PathBuf,
    previews: Previews,
    detector: Arc<Detector>,
    flatpak: bool,
}

impl Core {
    /// Wires everything up without starting anything; see [`launch`](Self::launch).
    pub fn new(paths: CorePaths, launcher: Launcher, pool: SqlitePool) -> (Self, EventReceiver) {
        let (events, receiver) = channel();
        let flatpak = launcher.is_flatpak();
        let updater = UpdaterConfig {
            platform: Platform::current(),
            flatpak,
            exe_dir: launcher.exe_dir().to_path_buf(),
            data_dir: launcher.data_dir().to_path_buf(),
        };
        let previews = Previews::new(mpv_libraries(launcher.exe_dir()), paths.cache_dir.join("previews"));
        // Next to the running app, which may be anywhere: also in Downloads or on the disk image.
        let programs = cfg!(target_os = "macos").then(|| launcher.exe_dir().to_path_buf());
        let runner = SidecarRunner::new(launcher);
        let settings = settings::store(pool.clone());
        let kv = kv::store(pool.clone());
        let repo = Repo::new(pool);
        let downloads = Manager::new(
            repo.clone(),
            runner.clone(),
            events.clone(),
            programs.as_deref(),
        );
        let service = Service::new(ForOthers {
            downloads: downloads.clone(),
            repo: repo.clone(),
            lookups: Arc::new(Detector::for_everything()),
        });
        let integrations = Integrations::new(
            events.clone(),
            service,
            paths.config_dir.join("integrations.json"),
        );
        let core = Self {
            downloads,
            integrations,
            pot: PotServer::new(
                runner.clone(),
                events.clone(),
                linux_resource_dir(flatpak, &paths.resource_dir).join(pot::SCRIPT),
            ),
            ytdlp: YtDlp::new(runner, events.clone(), updater),
            extension: Extension::new(events, !flatpak, paths.extension_config),
            repo,
            settings,
            kv,
            resource_dir: paths.resource_dir,
            home_dir: paths.home_dir,
            previews,
            detector: Arc::default(),
            flatpak,
        };
        (core, receiver)
    }

    /// The work done once per app start: recover interrupted downloads and bring the PO-token and
    /// extension servers in line with the saved choices.
    pub async fn launch(&self) {
        tokio::join!(self.extension.apply(), self.integrations.apply(), async {
            self.downloads.recover().await;
            if let Err(e) = self.sync_pot().await {
                log::warn!("Could not start the POT server at launch: {e}");
            }
        });
    }

    /// Starts, stops or restarts the PO-token server to match the saved settings.
    pub async fn sync_pot(&self) -> Result<(), String> {
        let settings = self.repo.load_settings().await.map_err(|e| e.to_string())?;
        self.pot.apply(&settings).await
    }

    /// Puts every setting back to its default, including the extension port, which is stored
    /// elsewhere.
    pub async fn reset_settings(&self) -> Result<(), String> {
        self.settings.reset().await.map_err(|e| e.to_string())?;
        let extension = self.extension.reset().await;
        let integrations = self.integrations.reset().await;
        // PO tokens are off by default, so this stops the server. It must, whatever went wrong before.
        self.sync_pot().await?;
        extension.map(|_| ()).and(integrations)
    }

    /// Plays a video that a search has found. `fresh` asks yt-dlp for its streams again, which
    /// also happens if they have expired.
    pub async fn preview(&self, media: Media, fresh: bool) -> Result<Box<dyn Player>, PreviewError> {
        let settings = self.repo.load_settings().await.map_err(|e| e.to_string())?;
        let proxy = preview_proxy(&settings)?;
        let max_side = self.settings.load().await.map_err(|e| e.to_string())?.preview_max_side();
        let now = time::OffsetDateTime::now_utc().unix_timestamp();
        let source = match Source::find(&media, now, max_side).filter(|_| !fresh) {
            Some(source) => source,
            None => {
                let url = media.webpage_url.or(media.original_url).ok_or_else(|| "The video has no address".to_string())?;
                let json = self.downloads.fetch_streams(&url).await?;
                Source::find(&Media::from_json(&json), now, max_side).ok_or_else(|| "There is no stream to play".to_string())?
            }
        };
        let previews = self.previews.clone();
        tokio::task::spawn_blocking(move || previews.open(&source, proxy.as_deref()))
            .await
            .map_err(|e| e.to_string())?
    }

    /// Looks up the video of a page that the browser shows.
    pub async fn detect(&self, url: &str) -> Result<Detected, String> {
        self.detector.detect(url, || self.downloads.detect(url)).await
    }

    /// One that [`detect`](Self::detect) has found not long ago.
    pub fn detected(&self, id: &str) -> Option<Detected> {
        self.detector.get(id)
    }

    /// Downloads and installs the update that `updater` has found. The app must quit afterwards.
    pub async fn install_update(&self, updater: &Updater, progress: impl Fn(f64)) -> Result<Next, String> {
        let update = updater.download(progress).await?;
        // Its files can't be replaced on Windows while it is running.
        self.pot.shutdown();
        let result = update.install().await;
        if result.is_err() {
            if let Err(e) = self.sync_pot().await {
                log::warn!("Could not start the POT server again: {e}");
            }
        }
        result
    }

    /// Pauses every download and ends the helper processes, which would outlive the app.
    pub async fn shutdown(&self) {
        // The app crashes on its way out if mpv is still running, or was a moment ago.
        let previews = async {
            let previews = self.previews.clone();
            if let Ok(true) = tokio::task::spawn_blocking(move || previews.close()).await {
                tokio::time::sleep(Duration::from_millis(150)).await;
            }
        };
        tokio::join!(self.downloads.shutdown(), previews);
        self.pot.shutdown();
    }

    pub async fn register_macos(&self) -> Result<(), String> {
        if !cfg!(target_os = "macos") {
            return Err("macOS registration only applies on macOS".into());
        }
        let (resources, home) = (self.resource_dir.clone(), self.home_dir.clone());
        tokio::task::spawn_blocking(move || copy_files(&resources, &home, &macos_files()))
            .await
            .map_err(|e| e.to_string())?
    }

    pub async fn register_linux(&self) -> Result<(), String> {
        if !cfg!(target_os = "linux") {
            return Err("Linux registration only applies on Linux".into());
        }
        let flatpak = self.flatpak;
        let resources = linux_resource_dir(flatpak, &self.resource_dir);
        let home = self.home_dir.clone();
        tokio::task::spawn_blocking(move || copy_files(&resources, &home, &linux_files(flatpak)))
            .await
            .map_err(|e| e.to_string())?
    }
}

/// The parts of the app that other programs may use.
struct ForOthers {
    downloads: Manager<SidecarRunner, EventSender>,
    repo: Repo,
    lookups: Arc<Detector>,
}

impl Operations for ForOthers {
    fn lookup(&self, url: &str) -> BoxFuture<'static, Result<Detected, String>> {
        let (downloads, lookups, url) =
            (self.downloads.clone(), self.lookups.clone(), url.to_owned());
        Box::pin(async move { lookups.detect(&url, || downloads.lookup(&url)).await })
    }

    fn found(&self, id: &str) -> Option<Detected> {
        self.lookups.get(id)
    }

    fn settings(&self) -> BoxFuture<'static, Result<DownloadSettings, String>> {
        let repo = self.repo.clone();
        Box::pin(async move { repo.load_settings().await.map_err(|e| e.to_string()) })
    }

    fn downloads(&self) -> BoxFuture<'static, Result<Vec<DownloadState>, String>> {
        let downloads = self.downloads.clone();
        Box::pin(async move { downloads.list_states().await })
    }

    fn download(&self, id: &str) -> BoxFuture<'static, Result<Option<DownloadState>, String>> {
        let (downloads, id) = (self.downloads.clone(), id.to_owned());
        Box::pin(async move { downloads.state(&id).await })
    }

    fn start(&self, params: StartParams) -> BoxFuture<'static, Result<String, String>> {
        let downloads = self.downloads.clone();
        Box::pin(async move { downloads.start_download(params).await })
    }

    fn pause(&self, id: &str) -> BoxFuture<'static, Result<(), String>> {
        let (downloads, id) = (self.downloads.clone(), id.to_owned());
        Box::pin(async move { downloads.pause_download(&id).await })
    }

    fn resume(&self, id: &str) -> BoxFuture<'static, Result<(), String>> {
        let (downloads, id) = (self.downloads.clone(), id.to_owned());
        Box::pin(async move { downloads.resume_download(&id).await })
    }

    fn cancel(&self, id: &str) -> BoxFuture<'static, Result<(), String>> {
        let (downloads, id) = (self.downloads.clone(), id.to_owned());
        Box::pin(async move { downloads.cancel_download(&id).await })
    }

    fn remove(&self, id: &str, delete_files: bool) -> BoxFuture<'static, Result<(), String>> {
        let (downloads, id) = (self.downloads.clone(), id.to_owned());
        Box::pin(async move { downloads.remove_download(&id, delete_files).await })
    }
}

/// Streams are only sent to the address that asked for them, and nobody who uses a proxy wants to be
/// seen without it. So without a way through it there is no preview.
fn preview_proxy(settings: &DownloadSettings) -> Result<Option<String>, String> {
    let proxy = &settings.proxy_url;
    if !settings.use_proxy || proxy.is_empty() {
        return Ok(None);
    }
    let scheme = proxy.split_once("://").map(|(scheme, _)| scheme.to_lowercase()).unwrap_or_default();
    // The player refuses those that its version of mpv doesn't know.
    match scheme.as_str() {
        "http" | "https" | "socks4" | "socks4a" | "socks5" | "socks5h" => Ok(Some(proxy.clone())),
        _ => Err("Previews don't work with this kind of proxy".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{self, Config};
    use crate::events::CoreEvent;

    async fn core(dir: &Path, flatpak: bool) -> (Core, EventReceiver) {
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let extension_config = dir.join("msghost-config.json");
        config::save_to(&extension_config, &Config { port, enabled: true }).unwrap();
        let paths = CorePaths {
            config_dir: dir.join("config"),
            resource_dir: dir.join("resources"),
            home_dir: dir.join("home"),
            cache_dir: dir.join("cache"),
            extension_config,
        };
        let pool = open_database(&paths.config_dir).await.unwrap();
        Core::new(paths, Launcher::new(dir.join("bin"), dir.join("data"), flatpak), pool)
    }

    /// Stands in for the PO-token server: it only has to keep running.
    #[cfg(unix)]
    async fn run_pot_server(core: &Core, dir: &Path) {
        use std::os::unix::fs::PermissionsExt;
        let server = dir.join("bin/deno");
        std::fs::create_dir(server.parent().unwrap()).unwrap();
        std::fs::write(&server, "#!/bin/sh\nexec sleep 30\n").unwrap();
        std::fs::set_permissions(&server, std::fs::Permissions::from_mode(0o755)).unwrap();
        core.settings.update(|s| s.downloads.use_potoken = true).await.unwrap();
        core.sync_pot().await.unwrap();
        assert!(core.pot.status().pid.is_some());
    }

    /// Installing always fails on Linux.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn the_pot_server_comes_back_when_an_update_fails() {
        use crate::updater::{manifest::Package, testing};
        let dir = tempfile::tempdir().unwrap();
        let (core, _events) = core(dir.path(), false).await;
        run_pot_server(&core, dir.path()).await;
        let before = core.pot.status().pid;

        let interrupted = testing::offering("linux", Some(Package::Deb), 9).await;
        interrupted.find("1.0.0").await.unwrap();
        assert!(core.install_update(&interrupted, |_| {}).await.is_err());
        assert_eq!(core.pot.status().pid, before, "there was no reason to stop it yet");

        let updater = testing::offering("linux", Some(Package::Deb), testing::FILE.len()).await;
        updater.find("1.0.0").await.unwrap();
        assert!(core.install_update(&updater, |_| {}).await.unwrap_err().contains("package manager"));
        let after = core.pot.status().pid;
        assert!(after.is_some() && after != before);
        core.shutdown().await;
    }

    #[tokio::test]
    async fn no_preview_starts_once_the_app_is_closing() {
        let dir = tempfile::tempdir().unwrap();
        let (core, _events) = core(dir.path(), false).await;
        core.shutdown().await;
        let media = Media::from_json(&serde_json::json!({
            "_type": "video",
            "formats": [{
                "url": "http://127.0.0.1:9/v", "protocol": "http", "height": 360, "vcodec": "avc1", "acodec": "mp4a",
            }],
        }));
        assert_eq!(core.preview(media, false).await.err(), Some(PreviewError::Other("The app is closing".into())));
    }

    /// Needs the network, `npm run download` and mpv's library.
    #[cfg(unix)]
    #[tokio::test]
    #[ignore]
    async fn e2e_videos_of_several_sites_are_played() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("bin")).unwrap();
        for name in ["yt-dlp", "deno"] {
            let program = crate::sidecar::testing::bundled(name).canonicalize().unwrap();
            std::os::unix::fs::symlink(program, dir.path().join("bin").join(name)).unwrap();
        }
        let (core, _events) = core(dir.path(), false).await;
        let play = |name: &'static str, url: &'static str| {
            let core = core.clone();
            async move {
                let media = Media { webpage_url: Some(url.into()), ..Default::default() };
                let player = core.preview(media, true).await.map_err(|e| format!("{name}: {e:?}"))?;
                player.set_volume(0.);
                let feed = player.feed();
                let mut pictures = 0;
                loop {
                    let (picture, status) = feed.next().await;
                    pictures += usize::from(picture.is_some());
                    if let Some(e) = status.error {
                        return Err(format!("{name}: {e}"));
                    }
                    if status.time > 1.5 && !status.loading {
                        println!("{name}: {pictures} pictures, {status:?}");
                        return Ok(pictures > 0);
                    }
                }
            }
        };
        let limit = |play| tokio::time::timeout(Duration::from_secs(50), play);
        let (youtube, hls, file, song) = tokio::join!(
            limit(play("YouTube", "https://www.youtube.com/watch?v=aqz-KE-bpKQ")),
            limit(play("TED", "https://www.ted.com/talks/ken_robinson_says_schools_kill_creativity")),
            limit(play("Internet Archive", "https://archive.org/details/BigBuckBunny_124")),
            limit(play("SoundCloud", "https://soundcloud.com/forss/flickermood")),
        );
        println!("{youtube:?} {hls:?} {file:?} {song:?}");
        assert_eq!((youtube, hls, file), (Ok(Ok(true)), Ok(Ok(true)), Ok(Ok(true))));
        assert_eq!(song, Ok(Ok(false)), "only sound");
        core.shutdown().await;
    }

    #[test]
    fn a_preview_never_goes_around_the_proxy() {
        let proxy = |on, url: &str| {
            let settings = DownloadSettings { use_proxy: on, proxy_url: url.into(), ..Default::default() };
            preview_proxy(&settings)
        };
        assert_eq!(proxy(false, "http://p:1"), Ok(None));
        assert_eq!(proxy(true, ""), Ok(None), "yt-dlp doesn't use one either");
        assert_eq!(proxy(true, "http://p:1"), Ok(Some("http://p:1".into())));
        for known in ["https://p:1", "socks4://p:1", "socks4a://p:1", "socks5://u:p@p:1", "socks5h://p:1", "SOCKS5://p:1"] {
            assert_eq!(proxy(true, known), Ok(Some(known.into())));
        }
        assert!(proxy(true, "ftp://p:1").is_err(), "mpv would ignore it");
        assert!(proxy(true, "p:1").is_err());
    }

    #[tokio::test]
    async fn the_database_is_created_and_reopened() {
        let dir = tempfile::tempdir().unwrap();
        let config_dir = dir.path().join("new/config");
        let pool = open_database(&config_dir).await.unwrap();
        sqlx::query("INSERT INTO settings (key, value) VALUES ('k', 'v')").execute(&pool).await.unwrap();
        pool.close().await;
        assert!(config_dir.join("database.db").exists());

        let pool = open_database(&config_dir).await.unwrap();
        let value: String =
            sqlx::query_scalar("SELECT value FROM settings WHERE key = 'k'").fetch_one(&pool).await.unwrap();
        assert_eq!(value, "v");
    }

    #[tokio::test]
    async fn an_unreadable_database_is_an_error_not_a_reset() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("database.db"), "this is not a database, but it is long enough").unwrap();
        assert!(open_database(dir.path()).await.is_err());
        assert!(std::fs::read(dir.path().join("database.db")).unwrap().starts_with(b"this is not"));
    }

    #[tokio::test]
    async fn launching_starts_the_extension_server_and_shutdown_is_clean() {
        let dir = tempfile::tempdir().unwrap();
        let (core, mut events) = core(dir.path(), false).await;
        core.launch().await;
        assert!(core.extension.status().await.running);
        assert!(matches!(events.recv().await, Some(CoreEvent::WsState(s)) if s.running));
        assert!(core.downloads.list_states().await.unwrap().is_empty());
        core.shutdown().await;
        assert!(!core.pot.status().running);
    }

    #[tokio::test]
    async fn flatpak_launches_without_the_extension_server() {
        let dir = tempfile::tempdir().unwrap();
        let (core, _events) = core(dir.path(), true).await;
        core.launch().await;
        assert!(!core.extension.status().await.running);
    }

    #[tokio::test]
    async fn resetting_restores_the_defaults_everywhere_but_keeps_other_values() {
        let dir = tempfile::tempdir().unwrap();
        let (core, _events) = core(dir.path(), false).await;
        // Resetting restarts a running server on the real default port, which may be taken.
        core.extension.stop().await.unwrap();
        core.settings.update(|s| s.quit_on_close = true).await.unwrap();
        core.kv.update(|kv| kv.ytdlp_update_last_check = Some(1)).await.unwrap();
        assert_ne!(core.extension.config().await.port, Config::default().port);

        core.reset_settings().await.unwrap();
        assert!(core.settings.is_empty().await.unwrap());
        assert_eq!(core.extension.config().await.port, Config::default().port);
        assert!(!core.pot.status().running);
        assert_eq!(core.kv.load().await.unwrap().ytdlp_update_last_check, Some(1));
    }

    /// The settings are gone by then, so the PO-token server has to follow them.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_reset_goes_on_when_the_extension_config_cannot_be_saved() {
        let dir = tempfile::tempdir().unwrap();
        let (core, _events) = core(dir.path(), false).await;
        core.extension.stop().await.unwrap();
        run_pot_server(&core, dir.path()).await;

        let config = dir.path().join("msghost-config.json");
        std::fs::remove_file(&config).unwrap();
        std::fs::create_dir(&config).unwrap();
        assert!(core.reset_settings().await.is_err());
        assert!(core.settings.is_empty().await.unwrap());
        assert_eq!(core.pot.status().pid, None);
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn linux_registration_reports_missing_resources() {
        let dir = tempfile::tempdir().unwrap();
        let (core, _events) = core(dir.path(), false).await;
        assert!(core.register_linux().await.unwrap_err().contains("Failed to copy"));
        assert!(core.register_macos().await.is_err());
    }
}

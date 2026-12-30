//! Starting, showing, closing and quitting the app. The window comes and goes; everything else
//! keeps running until the user quits.

use crate::backend::Loaded;
use crate::connection;
use crate::state::{AppState, Page, ToastKind};
use crate::window::{self, MainWindow};
use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use futures::{FutureExt, StreamExt};
use gpui_kit::{App, AsyncApp, Global, Task, Window, WindowBounds, WindowHandle};
use neodlp_core::downloader::manager::LogLevel;
use neodlp_core::kv::KvPairs;
use neodlp_core::logic::detected::offer;
use neodlp_core::logic::registration;
use neodlp_core::logic::startup::{Facts, StartupPlan};
use neodlp_core::logic::validate;
use neodlp_core::logic::ytdlp_update::UpdateReport;
use neodlp_core::paths::{APP_ID, APP_NAME};
use neodlp_core::tools::ytdlp::Platform;
use neodlp_core::updater::install::Next;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// The source of the app's own lines in the log viewer.
const LOG_SOURCE: &str = "NEODLP";
pub const UPDATE_ADVICE: &str = "A newer version of NeoDLP is available. Please update to the \
                                 latest version for the best experience.";

/// What the tray icon or a second launch of the app can ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopRequest {
    Show,
    Quit,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Quit {
    #[default]
    No,
    /// The window is gone; downloads and helper programs are being stopped.
    ShuttingDown,
    Done,
}

#[derive(Default)]
enum MainWindowState {
    #[default]
    Closed,
    Opening,
    Open(WindowHandle<MainWindow>),
}

#[derive(Default)]
struct Lifecycle {
    window: MainWindowState,
    /// Where the window was when it was last closed.
    bounds: Option<WindowBounds>,
    quit: Quit,
    /// Brings the open window to the front where [`Window::activate_window`] isn't enough.
    raise: Option<Box<dyn Fn()>>,
}

impl Global for Lifecycle {}

/// To be called after [`start`]. Without it, tests don't touch the desktop.
pub fn set_raise(raise: impl Fn() + 'static, cx: &mut App) {
    cx.global_mut::<Lifecycle>().raise = Some(Box::new(raise));
}

fn quit_stage(cx: &App) -> Quit {
    cx.global::<Lifecycle>().quit
}

/// Starts everything the app does at launch. Needs [`AppState`]. `hidden` is for autostart: the app
/// then waits in the tray.
pub fn start(hidden: bool, cx: &mut App) {
    cx.set_global(Lifecycle::default());
    // Without this the system shows no notifications of ours.
    cx.set_app_identity(APP_ID, APP_NAME);
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            cx.global_mut::<Lifecycle>().window = MainWindowState::Closed;
        }
    })
    .detach();
    cx.on_app_quit(|cx| {
        // Reached without `quit` when the system ends the app, e.g. on logging out.
        if quit_stage(cx) != Quit::Done {
            AppState::get(cx).backend.shutdown_blocking();
        }
        std::future::ready(())
    })
    .detach();
    if !hidden {
        show_window(cx);
    }
    connection::watch(cx);
    let launch = AppState::get(cx).backend.launch();
    cx.spawn(async move |cx| {
        futures::join!(launch, load(cx));
    })
    .detach();
}

/// Opens the window, or brings it to the front.
pub fn show_window(cx: &mut App) {
    if quit_stage(cx) != Quit::No {
        return;
    }
    match &cx.global::<Lifecycle>().window {
        MainWindowState::Opening => return,
        MainWindowState::Open(window) => {
            let window = *window;
            cx.activate(true);
            let _ = window.update(cx, |_, window, _| window.activate_window());
            if let Some(raise) = &cx.global::<Lifecycle>().raise {
                raise();
            }
            return;
        }
        MainWindowState::Closed => {}
    }
    let options = window::options(cx.global::<Lifecycle>().bounds, cx);
    cx.global_mut::<Lifecycle>().window = MainWindowState::Opening;
    let opening = cx.open_window(options, MainWindow::build);
    cx.spawn(async move |cx| {
        let opened = opening.await;
        cx.update(|cx| match opened {
            Ok(window) if quit_stage(cx) == Quit::No => {
                cx.global_mut::<Lifecycle>().window = MainWindowState::Open(window);
                cx.activate(true);
            }
            Ok(window) => {
                let _ = window.update(cx, |_, window, _| window.remove_window());
            }
            Err(e) => {
                cx.global_mut::<Lifecycle>().window = MainWindowState::Closed;
                log::error!("Could not open the window: {e:#}");
                let body = "The window could not be opened. The log file has the details.";
                crate::bridge::notify("window", APP_NAME, body, cx);
            }
        });
    })
    .detach();
}

/// Must run whenever the window is about to close, whoever closes it.
pub fn before_closing(window: &mut Window, cx: &mut App) {
    let bounds = match window.window_bounds() {
        // It would open again without the video that was watched.
        WindowBounds::Fullscreen(before) => WindowBounds::Windowed(before),
        bounds => bounds,
    };
    cx.global_mut::<Lifecycle>().bounds = Some(bounds);
    if AppState::get(cx).settings.read(cx).values.quit_on_close {
        quit(cx);
    }
}

/// Stops the downloads and helper programs, then ends the app.
pub fn quit(cx: &mut App) {
    quit_and_start(None, cx);
}

/// Starts the app at `next` once this one has ended.
fn quit_and_start(next: Option<PathBuf>, cx: &mut App) {
    if quit_stage(cx) != Quit::No {
        return;
    }
    cx.global_mut::<Lifecycle>().quit = Quit::ShuttingDown;
    // Gone right away, although stopping yt-dlp can take a moment. A window that is just closing
    // itself can't be updated here and doesn't need it.
    for window in cx.windows() {
        let _ = window.update(cx, |_, window, _| window.remove_window());
    }
    let shutdown = AppState::get(cx).backend.shutdown();
    cx.spawn(async move |cx| {
        shutdown.await;
        cx.update(|cx| {
            cx.global_mut::<Lifecycle>().quit = Quit::Done;
            if let Some(path) = next {
                cx.set_restart_path(path);
                cx.set_restart_arguments(Vec::new());
                // Also quits, if the new one can be started.
                cx.restart();
            }
            cx.quit();
        });
    })
    .detach();
}

#[cfg(target_os = "macos")]
gpui_kit::actions!(neodlp, [QuitApp, CloseWindow]);

/// macOS expects every app to have a menu, and its shortcuts come from there.
#[cfg(target_os = "macos")]
pub fn set_app_menu(cx: &mut App) {
    use gpui_kit::{KeyBinding, Menu, MenuItem};
    cx.on_action(|_: &QuitApp, cx| quit(cx));
    cx.on_action(|_: &CloseWindow, cx| {
        if let MainWindowState::Open(window) = cx.global::<Lifecycle>().window {
            let _ = window.update(cx, |_, window, cx| {
                before_closing(window, cx);
                window.remove_window();
            });
        }
    });
    cx.bind_keys([
        KeyBinding::new("cmd-q", QuitApp, None),
        KeyBinding::new("cmd-w", CloseWindow, None),
    ]);
    cx.set_menus([
        Menu::new(APP_NAME).items([MenuItem::action("Quit NeoDLP", QuitApp)]),
        Menu::new("Window").items([MenuItem::action("Close Window", CloseWindow)]),
    ]);
}

/// Serves the tray icon and later launches of the app.
pub fn listen_to_desktop(
    mut requests: UnboundedReceiver<DesktopRequest>,
    cx: &mut App,
) -> Task<()> {
    cx.spawn(async move |cx| {
        while let Some(request) = requests.next().await {
            cx.update(|cx| match request {
                DesktopRequest::Show => show_window(cx),
                DesktopRequest::Quit => quit(cx),
            });
        }
    })
}

/// Every request gets an answer, or the extension would keep waiting for one.
pub fn extension_request(id: u64, request: &Value, cx: &mut App) {
    let app = AppState::get(cx);
    let answer = |answer: Value| app.backend.answer_extension(id, answer.to_string());
    let failure = |code: &str| json!({ "status": "error", "code": code });
    let text = |key: &str| request[key].as_str().unwrap_or_default();
    match text("command") {
        "download" => {
            search_from_browser(text("url"), &app, cx);
            answer(json!({ "status": "success" }));
        }
        "ping" => answer(json!({
            "status": "success",
            "version": app.environment.version,
            "detects": true,
        })),
        "detect" => {
            // Anything else, such as an option for yt-dlp, has no business here.
            let url = validate::search_url(text("url"));
            let web = |url: &String| url.starts_with("https://") || url.starts_with("http://");
            let Some(url) = url.ok().filter(web) else {
                return answer(failure("nothing"));
            };
            let detecting = app.backend.detect(&url);
            let backend = app.backend.clone();
            cx.spawn(async move |_| {
                let answer = match detecting.await {
                    Ok(found) => {
                        let video = offer(&found.id, &found.media);
                        json!({ "status": "success", "video": video })
                    }
                    Err(_) => json!({ "status": "error", "code": "nothing" }),
                };
                backend.answer_extension(id, answer.to_string());
            })
            .detach();
        }
        "choose" => {
            let offered = app.backend.detected(text("id")).is_some_and(|detected| {
                app.chosen
                    .update(cx, |chosen, cx| chosen.offer(detected, text("format"), cx))
            });
            // The extension then looks it up again.
            if !offered {
                return answer(failure("expired"));
            }
            show_window(cx);
            answer(json!({ "status": "success" }));
        }
        _ => answer(json!({ "status": "error", "message": "Unknown command" })),
    }
}

fn search_from_browser(url: &str, app: &AppState, cx: &mut App) {
    show_window(cx);
    app.page.update(cx, |page, cx| {
        *page = Page::Downloader;
        cx.notify();
    });
    if !url.is_empty() {
        let message =
            format!("Received search request from neodlp browser extension for URL: {url}");
        app.log(LogLevel::Info, LOG_SOURCE, message, cx);
        app.downloader
            .update(cx, |downloader, cx| downloader.request(url, cx));
    }
}

/// Reads the saved data, then does what is due at launch.
async fn load(cx: &mut AsyncApp) {
    let app = cx.update(|cx| AppState::get(cx));
    let loaded = match app.backend.load().await {
        Ok(loaded) => loaded,
        Err(e) => {
            cx.update(|cx| {
                app.log(
                    LogLevel::Error,
                    LOG_SOURCE,
                    format!("Could not read the saved data: {e}"),
                    cx,
                );
                app.toast(
                    ToastKind::Error,
                    "Could not read your downloads and settings",
                    e,
                    cx,
                );
            });
            return;
        }
    };
    app.backend.set_download_dir(&loaded.settings.download_dir);
    let plan = plan(&app, &loaded);
    cx.update(|cx| {
        app.settings.update(cx, |settings, cx| {
            settings.set_loaded(loaded.settings, loaded.uses_defaults, loaded.kv);
            cx.notify();
        });
        app.downloads.update(cx, |downloads, cx| {
            downloads.set_loaded(loaded.downloads);
            cx.notify();
        });
        read_ytdlp_version(cx);
        if plan.register {
            register(cx).detach();
        }
        if plan.check_app_update {
            check_app_update(cx).detach();
        }
        if plan.update_ytdlp {
            update_ytdlp(cx).detach();
        }
    });
}

fn plan(app: &AppState, loaded: &Loaded) -> StartupPlan {
    let environment = &app.environment;
    StartupPlan::new(&Facts {
        platform: environment.platform,
        flatpak: environment.flatpak,
        app_version: environment.version,
        registered_version: loaded.kv.registered_version(environment.platform),
        ytdlp_auto_update: loaded.settings.ytdlp_auto_update,
        ytdlp_last_check: loaded.kv.ytdlp_update_last_check,
        now: now_ms(),
    })
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as i64)
}

fn read_ytdlp_version(cx: &mut App) {
    let app = AppState::get(cx);
    let version = app.backend.ytdlp_version();
    cx.spawn(async move |cx| match version.await {
        Ok(version) => app.tools.update(cx, |tools, cx| {
            tools.ytdlp_version = Some(version);
            cx.notify();
        }),
        Err(e) => log::warn!("Could not read yt-dlp's version: {e}"),
    })
    .detach();
}

/// Puts this version's integration files in place.
fn register(cx: &mut App) -> Task<()> {
    let app = AppState::get(cx);
    let (platform, version) = (app.environment.platform, app.environment.version);
    let name = if platform == Platform::MacOs {
        "macOS"
    } else {
        "Linux"
    };
    app.log(
        LogLevel::Info,
        LOG_SOURCE,
        format!("Running {name} registration"),
        cx,
    );
    cx.spawn(async move |cx| {
        let remember = {
            let app = app.clone();
            let mut cx = cx.clone();
            async move {
                save_kv(
                    &app,
                    move |kv| kv.set_registered_version(platform, version),
                    &mut cx,
                )
                .await
            }
        };
        let update = app.environment.flatpak.then(|| {
            let cx = cx.clone();
            async move { cx.update(update_ytdlp).await }
        });
        let result = registration::register(app.backend.register(), remember, update).await;
        cx.update(|cx| match result {
            Ok(()) => app.log(
                LogLevel::Info,
                LOG_SOURCE,
                format!("{name} registration successful"),
                cx,
            ),
            Err(e) => app.log(
                LogLevel::Error,
                LOG_SOURCE,
                format!("{name} registration failed: {e}"),
                cx,
            ),
        });
    })
}

/// Updates yt-dlp and tells the user how it went.
pub fn update_ytdlp(cx: &mut App) -> Task<()> {
    let app = AppState::get(cx);
    let started = now_ms();
    let update = app
        .backend
        .update_ytdlp(app.settings.read(cx).values.ytdlp_update_channel.clone());
    set_updating(&app, true, cx);
    cx.spawn(async move |cx| {
        let report = match update.await {
            Ok(outcome) => UpdateReport::new(&outcome),
            Err(e) => {
                // Another update is running, which still owns the "updating" state.
                cx.update(|cx| app.toast(ToastKind::Error, "Update failed", e, cx));
                return;
            }
        };
        if report.success {
            if let Err(e) = save_kv(
                &app,
                move |kv| kv.ytdlp_update_last_check = Some(started),
                cx,
            )
            .await
            {
                log::warn!("Could not remember the yt-dlp update check: {e}");
            }
            cx.update(read_ytdlp_version);
        }
        cx.update(|cx| {
            set_updating(&app, false, cx);
            let kind = if report.success {
                ToastKind::Success
            } else {
                ToastKind::Error
            };
            app.toast(kind, report.title, report.description, cx);
        });
    })
}

/// Looks for a new version of the app and announces it.
fn check_app_update(cx: &mut App) -> Task<()> {
    let app = AppState::get(cx);
    let search = app.backend.find_app_update(app.environment.version);
    cx.spawn(async move |cx| {
        let found = search.await;
        cx.update(|cx| match found {
            Ok(Some(release)) => {
                let version = &release.version;
                let message = format!("App update available v{version}");
                app.log(LogLevel::Info, LOG_SOURCE, message, cx);
                let settings = &app.settings.read(cx).values;
                if settings.enable_notifications && settings.update_notification {
                    let title = format!("Update Available (v{version})");
                    crate::bridge::notify("app-update", &title, UPDATE_ADVICE, cx);
                }
                app.tools.update(cx, |tools, cx| {
                    tools.app_update = Some(release);
                    cx.notify();
                });
            }
            Ok(None) => {}
            Err(e) => {
                let message = format!("Could not check for a new version of NeoDLP: {e}");
                app.log(LogLevel::Warning, LOG_SOURCE, message, cx);
            }
        });
    })
}

/// Installs the new version, then ends the app so that it starts as the new one.
pub fn install_app_update(cx: &mut App) -> Task<()> {
    let app = AppState::get(cx);
    let tools = app.tools.read(cx);
    let Some(version) = tools
        .app_update
        .as_ref()
        .map(|release| release.version.clone())
    else {
        return Task::ready(());
    };
    if tools.installing.is_some() || app.downloads.read(cx).ongoing() > 0 {
        return Task::ready(());
    }
    let message = format!("Downloading and installing app update v{version}");
    app.log(LogLevel::Info, LOG_SOURCE, message, cx);
    set_installing(&app, Some(0.), cx);
    let (sender, mut progress) = unbounded();
    let install = app.backend.install_app_update(sender);
    cx.spawn(async move |cx| {
        let show_progress = async {
            let cx = cx.clone();
            while let Some(mut percent) = progress.next().await {
                while let Ok(newer) = progress.try_recv() {
                    percent = newer;
                }
                let percent = (percent * 10.).round() / 10.;
                cx.update(|cx| set_installing(&app, Some(percent), cx));
            }
        };
        // Done with the installation, whoever still holds the other end of the channel.
        let installed = futures::select_biased! {
            installed = install.fuse() => installed,
            () = show_progress.then(|()| futures::future::pending()).fuse() => unreachable!(),
        };
        cx.update(|cx| match installed {
            Ok(Next::Quit) => quit(cx),
            Ok(Next::Restart(path)) => quit_and_start(Some(path), cx),
            Err(e) => {
                set_installing(&app, None, cx);
                let message = format!("Could not install the app update: {e}");
                app.log(LogLevel::Error, LOG_SOURCE, message, cx);
                app.toast(ToastKind::Error, "Update failed", e, cx);
            }
        });
    })
}

fn set_installing(app: &AppState, percent: Option<f64>, cx: &mut App) {
    app.tools.update(cx, |tools, cx| {
        if tools.installing != percent {
            tools.installing = percent;
            cx.notify();
        }
    });
}

fn set_updating(app: &AppState, updating: bool, cx: &mut App) {
    app.tools.update(cx, |tools, cx| {
        tools.updating_ytdlp = updating;
        cx.notify();
    });
}

pub async fn save_kv(
    app: &AppState,
    change: impl FnOnce(&mut KvPairs) + Send + 'static,
    cx: &mut AsyncApp,
) -> Result<(), String> {
    let kv = app.backend.update_kv(Box::new(change)).await?;
    app.settings.update(cx, |settings, cx| {
        settings.kv = kv;
        cx.notify();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Environment, ToastKind};
    use crate::testing::{FakeBackend, download, video};
    use futures::channel::oneshot;
    #[cfg(target_os = "linux")]
    use gpui_kit::{Decorations, Tiling, test::TestWindowExt};
    use gpui_kit::{TestAppContext, VisualTestContext, px, size};
    use neodlp_core::tools::ytdlp::UpdateOutcome;
    use neodlp_core::updater::install::Next;
    use std::rc::Rc;

    fn loaded() -> Loaded {
        Loaded {
            uses_defaults: true,
            // The default depends on the platform.
            settings: neodlp_core::settings::Settings {
                ytdlp_auto_update: true,
                ..Default::default()
            },
            downloads: vec![download("a", "paused")],
            // Nothing to do at launch unless a test says so.
            kv: KvPairs {
                linux_registered_version: Some("1.0.0".into()),
                ytdlp_update_last_check: Some(i64::MAX / 2),
                disclaimer_accepted: true,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn start_with(
        backend: &Rc<FakeBackend>,
        environment: Environment,
        hidden: bool,
        cx: &mut TestAppContext,
    ) -> AppState {
        let app = cx.update(|cx| {
            let app = AppState::install(backend.clone(), environment, cx);
            crate::theme::install(cx);
            start(hidden, cx);
            app
        });
        cx.run_until_parked();
        app
    }

    fn start_app(loaded: Loaded, cx: &mut TestAppContext) -> (Rc<FakeBackend>, AppState) {
        let backend = FakeBackend::new(loaded);
        let app = start_with(&backend, Environment::test(), false, cx);
        (backend, app)
    }

    fn quits_on_close() -> Loaded {
        let mut loaded = loaded();
        loaded.settings.quit_on_close = true;
        loaded
    }

    /// Like the window manager's close button.
    fn close_from_outside(cx: &mut TestAppContext) {
        let mut window = VisualTestContext::from_window(cx.windows()[0], cx);
        assert!(window.simulate_close(), "the app agrees");
        window.update(|window, _| window.remove_window());
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn launching_loads_everything_and_opens_the_window(cx: &mut TestAppContext) {
        let (backend, app) = start_app(loaded(), cx);
        assert_eq!(
            backend.calls(),
            [
                "launch",
                "load",
                "set_download_dir \"\"",
                "ytdlp_version",
                "find_app_update 1.0.0",
                "announcements",
                "sponsored",
                "report_activity None"
            ]
        );
        assert_eq!(cx.windows().len(), 1);
        assert_eq!(
            cx.app_identity().unwrap().0,
            "com.neosubhamoy.neodlp",
            "needed for notifications"
        );
        cx.update(|cx| {
            assert!(app.downloads.read(cx).get("a").is_some());
            assert!(app.settings.read(cx).uses_defaults);
            assert_eq!(
                app.tools.read(cx).ytdlp_version.as_deref(),
                Some("2026.12.01")
            );
        });
    }

    #[gpui_kit::test]
    fn a_hidden_launch_works_without_a_window(cx: &mut TestAppContext) {
        let backend = FakeBackend::new(loaded());
        start_with(&backend, Environment::test(), true, cx);
        assert!(cx.windows().is_empty());
        assert!(
            backend
                .calls()
                .contains(&"set_download_dir \"\"".to_string())
        );
        cx.update(show_window);
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 1);
    }

    #[gpui_kit::test]
    fn showing_twice_opens_one_window(cx: &mut TestAppContext) {
        let backend = FakeBackend::new(loaded());
        start_with(&backend, Environment::test(), true, cx);
        cx.update(|cx| {
            show_window(cx);
            show_window(cx);
        });
        cx.run_until_parked();
        cx.update(show_window);
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 1);
    }

    #[gpui_kit::test]
    fn an_open_window_is_brought_to_the_front(cx: &mut TestAppContext) {
        let backend = FakeBackend::new(loaded());
        start_with(&backend, Environment::test(), true, cx);
        let raised = Rc::new(std::cell::Cell::new(0));
        let count = raised.clone();
        cx.update(|cx| set_raise(move || count.set(count.get() + 1), cx));
        cx.update(show_window);
        cx.run_until_parked();
        assert_eq!(raised.get(), 0, "a new window is in front already");
        let request = json!({ "command": "download", "url": "" });
        cx.update(|cx| extension_request(1, &request, cx));
        assert_eq!(raised.get(), 1);
    }

    #[gpui_kit::test]
    fn closing_keeps_the_app_running_by_default(cx: &mut TestAppContext) {
        let (backend, app) = start_app(loaded(), cx);
        cx.update(|cx| app.page.update(cx, |page, _| *page = Page::Library));
        let window = cx.windows()[0];
        cx.simulate_window_resize(window, size(px(900.), px(500.)));
        close_from_outside(cx);
        assert!(cx.windows().is_empty());
        assert!(!backend.calls().contains(&"shutdown".to_string()));

        cx.update(show_window);
        cx.run_until_parked();
        let size_again = cx.windows()[0]
            .update(cx, |_, window, _| window.bounds().size)
            .unwrap();
        assert_eq!(
            size_again,
            size(px(900.), px(500.)),
            "it reopens as it was left"
        );
        cx.update(|cx| assert_eq!(*app.page.read(cx), Page::Library));
    }

    #[gpui_kit::test]
    fn closing_quits_when_the_setting_says_so(cx: &mut TestAppContext) {
        let (backend, _) = start_app(quits_on_close(), cx);
        let (release, hold) = oneshot::channel();
        backend.hold_shutdown.replace(Some(hold));
        close_from_outside(cx);
        assert_eq!(backend.calls().last().unwrap(), "shutdown");
        assert!(cx.windows().is_empty(), "the window goes at once");
        assert_eq!(
            cx.update(|cx| quit_stage(cx)),
            Quit::ShuttingDown,
            "the downloads are still stopping"
        );

        cx.update(show_window);
        cx.run_until_parked();
        assert!(cx.windows().is_empty(), "it can't come back while quitting");

        release.send(()).unwrap();
        cx.run_until_parked();
        assert_eq!(cx.update(|cx| quit_stage(cx)), Quit::Done);
    }

    /// The old app only looked at the setting when it started.
    #[gpui_kit::test]
    fn a_changed_close_setting_applies_at_once(cx: &mut TestAppContext) {
        let (backend, app) = start_app(quits_on_close(), cx);
        cx.update(|cx| {
            app.settings
                .update(cx, |settings, _| settings.values.quit_on_close = false)
        });
        close_from_outside(cx);
        assert!(!backend.calls().contains(&"shutdown".to_string()));
    }

    #[gpui_kit::test]
    fn quitting_twice_shuts_down_once(cx: &mut TestAppContext) {
        let (backend, _) = start_app(loaded(), cx);
        cx.update(|cx| {
            quit(cx);
            quit(cx);
        });
        cx.run_until_parked();
        assert_eq!(
            backend
                .calls()
                .iter()
                .filter(|call| *call == "shutdown")
                .count(),
            1
        );
        // The system asks once more on the way out; everything has stopped by then.
        cx.quit();
        assert!(!backend.calls().contains(&"shutdown_blocking".to_string()));
    }

    #[gpui_kit::test]
    fn downloads_also_stop_when_the_system_ends_the_app(cx: &mut TestAppContext) {
        let (backend, _) = start_app(loaded(), cx);
        cx.quit();
        assert_eq!(backend.calls().last().unwrap(), "shutdown_blocking");
    }

    #[gpui_kit::test]
    fn the_extension_opens_the_window_and_starts_a_search(cx: &mut TestAppContext) {
        let backend = FakeBackend::new(loaded());
        let app = start_with(&backend, Environment::test(), true, cx);
        cx.update(|cx| {
            app.page.update(cx, |page, _| *page = Page::Settings);
            extension_request(
                1,
                &json!({ "command": "download", "url": "https://a.b/c", "argument": "" }),
                cx,
            );
        });
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 1);
        assert_eq!(
            backend.calls().last().unwrap(),
            r#"answer_extension {"status":"success"}"#
        );
        cx.update(|cx| {
            assert_eq!(*app.page.read(cx), Page::Downloader);
            assert_eq!(app.downloader.read(cx).url(), "https://a.b/c");
        });
    }

    fn ask(request: Value, backend: &FakeBackend, cx: &mut TestAppContext) -> Value {
        cx.update(|cx| extension_request(1, &request, cx));
        cx.run_until_parked();
        let calls = backend.calls();
        let answer = calls
            .iter()
            .rfind(|call| call.starts_with("answer_extension"));
        serde_json::from_str(answer.unwrap().trim_start_matches("answer_extension ")).unwrap()
    }

    #[gpui_kit::test]
    fn a_page_is_looked_up_without_opening_the_window(cx: &mut TestAppContext) {
        let backend = FakeBackend::new(loaded());
        start_with(&backend, Environment::test(), true, cx);
        assert_eq!(
            ask(json!({ "command": "ping" }), &backend, cx)["detects"],
            true
        );
        let page = json!({ "command": "detect", "url": "https://a.b/c" });
        assert_eq!(ask(page.clone(), &backend, cx)["code"], "nothing");
        *backend.metadata.borrow_mut() = Ok(video());
        let answer = ask(page, &backend, cx);
        assert_eq!(answer["video"]["id"], "found");
        assert_eq!(answer["video"]["groups"][0]["formats"][0]["id"], "best");
        assert!(cx.windows().is_empty());
        let before = backend
            .calls()
            .iter()
            .filter(|call| call.starts_with("detect"))
            .count();
        for url in ["--exec=x", "file:///etc/passwd", ""] {
            let answer = ask(json!({ "command": "detect", "url": url }), &backend, cx);
            assert_eq!(answer["code"], "nothing", "{url}");
        }
        let after = backend
            .calls()
            .iter()
            .filter(|call| call.starts_with("detect"))
            .count();
        assert_eq!(before, after, "yt-dlp never sees them");
    }

    #[gpui_kit::test]
    fn a_chosen_quality_opens_the_window_and_asks(cx: &mut TestAppContext) {
        let backend = FakeBackend::new(loaded());
        *backend.metadata.borrow_mut() = Ok(video());
        let app = start_with(&backend, Environment::test(), true, cx);
        let choose =
            |id: &str, format: &str| json!({ "command": "choose", "id": id, "format": format });
        for (id, format) in [("old", "best"), ("found", "999")] {
            assert_eq!(ask(choose(id, format), &backend, cx)["code"], "expired");
        }
        assert!(cx.windows().is_empty());
        assert_eq!(
            ask(choose("found", "137"), &backend, cx)["status"],
            "success"
        );
        assert_eq!(cx.windows().len(), 1);
        cx.update(|cx| assert!(app.chosen.read(cx).is_open()));
    }

    /// Without an answer the extension would wait forever.
    #[gpui_kit::test]
    fn unknown_extension_requests_are_answered_too(cx: &mut TestAppContext) {
        let backend = FakeBackend::new(loaded());
        start_with(&backend, Environment::test(), true, cx);
        cx.update(|cx| extension_request(1, &json!({ "command": "dance" }), cx));
        cx.run_until_parked();
        assert!(cx.windows().is_empty());
        assert!(
            backend
                .calls()
                .last()
                .unwrap()
                .contains(r#""status":"error""#)
        );
    }

    #[gpui_kit::test]
    fn a_new_version_registers_and_updates_ytdlp(cx: &mut TestAppContext) {
        let mut loaded = loaded();
        loaded.kv = KvPairs {
            linux_registered_version: Some("0.9.0".into()),
            ..Default::default()
        };
        let (backend, app) = start_app(loaded, cx);
        let calls = backend.calls();
        for call in [
            "register",
            "update_kv checked=false registered=Some(\"1.0.0\")",
            "update_ytdlp nightly",
            "update_kv checked=true registered=Some(\"0.9.0\")",
        ] {
            assert!(
                calls.contains(&call.to_string()),
                "{call} is missing in {calls:?}"
            );
        }
        assert_eq!(
            calls.iter().filter(|c| *c == "ytdlp_version").count(),
            2,
            "read again after the update"
        );
        cx.update(|cx| {
            let toasts = app
                .toasts
                .read(cx)
                .iter()
                .map(|t| t.title.to_string())
                .collect::<Vec<_>>();
            assert_eq!(toasts, ["Update successful"]);
            assert!(!app.tools.read(cx).updating_ytdlp);
        });
    }

    fn last_log(app: &AppState, cx: &App) -> String {
        let logs = app.logs.read(cx);
        logs.iter().next_back().unwrap().message.clone()
    }

    fn with_release(
        loaded: Loaded,
        environment: Environment,
        cx: &mut TestAppContext,
    ) -> (Rc<FakeBackend>, AppState) {
        let backend = FakeBackend::new(loaded);
        *backend.release.borrow_mut() = Ok(Some(crate::testing::release("2.0.0")));
        let app = start_with(&backend, environment, false, cx);
        (backend, app)
    }

    #[gpui_kit::test]
    fn a_new_version_of_the_app_is_announced(cx: &mut TestAppContext) {
        let mut loaded = loaded();
        loaded.settings.enable_notifications = true;
        loaded.settings.update_notification = true;
        let (_, app) = with_release(loaded, Environment::test(), cx);
        cx.update(|cx| {
            assert_eq!(
                app.tools.read(cx).app_update,
                Some(crate::testing::release("2.0.0"))
            );
            assert_eq!(last_log(&app, cx), "App update available v2.0.0");
        });
        let shown = cx.shown_system_notifications();
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].title, "Update Available (v2.0.0)");
    }

    #[gpui_kit::test]
    fn the_announcement_can_be_turned_off(cx: &mut TestAppContext) {
        let mut loaded = loaded();
        loaded.settings.enable_notifications = true;
        loaded.settings.update_notification = false;
        let (_, app) = with_release(loaded, Environment::test(), cx);
        assert!(cx.shown_system_notifications().is_empty());
        cx.update(|cx| {
            assert!(
                app.tools.read(cx).app_update.is_some(),
                "still in the sidebar"
            )
        });
    }

    #[gpui_kit::test]
    fn flatpak_does_not_look_for_versions(cx: &mut TestAppContext) {
        let flatpak = Environment {
            flatpak: true,
            ..Environment::test()
        };
        let (backend, app) = with_release(loaded(), flatpak, cx);
        let calls = backend.calls();
        assert!(!calls.iter().any(|call| call.starts_with("find_app_update")));
        cx.update(|cx| assert_eq!(app.tools.read(cx).app_update, None));
    }

    /// Being offline is nothing to bother the user with.
    #[gpui_kit::test]
    fn a_failed_check_is_only_logged(cx: &mut TestAppContext) {
        let backend = FakeBackend::new(loaded());
        *backend.release.borrow_mut() = Err("offline".into());
        let app = start_with(&backend, Environment::test(), false, cx);
        cx.update(|cx| {
            assert!(last_log(&app, cx).contains("offline"));
            assert_eq!(app.toasts.read(cx).iter().count(), 0);
        });
    }

    #[gpui_kit::test]
    fn the_app_quits_for_the_installer(cx: &mut TestAppContext) {
        let (backend, app) = with_release(loaded(), Environment::test(), cx);
        let (release, hold) = oneshot::channel();
        backend.hold_install.replace(Some(hold));
        cx.update(install_app_update).detach();
        cx.update(install_app_update).detach();
        cx.run_until_parked();
        cx.update(|cx| assert_eq!(app.tools.read(cx).installing, Some(0.)));
        let progress = backend.install_progress.take().unwrap();
        for percent in [12., 33.333] {
            progress.unbounded_send(percent).unwrap();
        }
        cx.run_until_parked();
        cx.update(|cx| assert_eq!(app.tools.read(cx).installing, Some(33.3)));
        assert_eq!(cx.update(|cx| quit_stage(cx)), Quit::No);

        release.send(()).unwrap();
        cx.run_until_parked();
        assert_eq!(cx.update(|cx| quit_stage(cx)), Quit::Done);
        let calls = backend.calls();
        let count = |name: &str| calls.iter().filter(|call| *call == name).count();
        assert_eq!((count("install_app_update"), count("shutdown")), (1, 1));
    }

    #[gpui_kit::test]
    fn the_replaced_app_is_started_again(cx: &mut TestAppContext) {
        let (backend, _) = with_release(loaded(), Environment::test(), cx);
        *backend.installing.borrow_mut() = Ok(Next::Restart("/Applications/NeoDLP.app".into()));
        let mut restarted = cx.expect_restart();
        cx.update(install_app_update).detach();
        cx.run_until_parked();
        assert_eq!(backend.calls().last().unwrap(), "shutdown");
        let (path, arguments) = restarted.try_recv().unwrap().expect("no restart");
        assert_eq!(path, Some("/Applications/NeoDLP.app".into()));
        assert!(
            arguments.is_empty(),
            "not hidden, even if it was started so"
        );
    }

    #[gpui_kit::test]
    fn a_failed_installation_leaves_the_app_running(cx: &mut TestAppContext) {
        let (backend, app) = with_release(loaded(), Environment::test(), cx);
        *backend.installing.borrow_mut() = Err("bad signature".into());
        cx.update(install_app_update).detach();
        cx.run_until_parked();
        assert_eq!(cx.update(|cx| quit_stage(cx)), Quit::No);
        cx.update(|cx| {
            let tools = app.tools.read(cx);
            assert_eq!((tools.installing, tools.app_update.is_some()), (None, true));
            let toast = app.toasts.read(cx).iter().next().unwrap().clone();
            assert_eq!(
                (toast.kind, toast.description.as_ref()),
                (ToastKind::Error, "bad signature")
            );
        });
    }

    #[gpui_kit::test]
    fn downloads_are_not_interrupted_by_an_update(cx: &mut TestAppContext) {
        let mut loaded = loaded();
        loaded.downloads = vec![download("a", "downloading")];
        let (backend, _) = with_release(loaded, Environment::test(), cx);
        cx.update(install_app_update).detach();
        cx.run_until_parked();
        assert!(!backend.calls().contains(&"install_app_update".to_string()));
    }

    #[gpui_kit::test]
    fn flatpak_updates_ytdlp_only_after_installing_it(cx: &mut TestAppContext) {
        let mut loaded = loaded();
        loaded.kv = KvPairs::default();
        let backend = FakeBackend::new(loaded);
        start_with(
            &backend,
            Environment {
                flatpak: true,
                ..Environment::test()
            },
            false,
            cx,
        );
        let calls = backend.calls();
        let position = |call: &str| calls.iter().position(|c| c == call).unwrap();
        assert!(position("register") < position("update_ytdlp nightly"));
        assert_eq!(
            calls
                .iter()
                .filter(|c| c.starts_with("update_ytdlp"))
                .count(),
            1
        );
    }

    #[gpui_kit::test]
    fn a_failed_registration_is_tried_again_next_time(cx: &mut TestAppContext) {
        let mut loaded = loaded();
        loaded.kv.linux_registered_version = None;
        let backend = FakeBackend::new(loaded);
        *backend.registering.borrow_mut() = Err("no space".into());
        let app = start_with(&backend, Environment::test(), false, cx);
        assert!(
            !backend
                .calls()
                .iter()
                .any(|call| call.starts_with("update_kv"))
        );
        cx.update(|cx| {
            let last = app
                .logs
                .read(cx)
                .iter()
                .next_back()
                .unwrap()
                .message
                .clone();
            assert_eq!(last, "Linux registration failed: no space");
        });
    }

    #[gpui_kit::test]
    fn a_failed_ytdlp_update_is_reported_and_not_counted(cx: &mut TestAppContext) {
        let (backend, app) = start_app(loaded(), cx);
        *backend.update.borrow_mut() = Ok(UpdateOutcome::Failed {
            message: "x".into(),
        });
        cx.update(update_ytdlp).detach();
        cx.run_until_parked();
        *backend.update.borrow_mut() = Err("An update is already running".into());
        cx.update(update_ytdlp).detach();
        cx.run_until_parked();
        assert!(
            !backend
                .calls()
                .iter()
                .any(|call| call.starts_with("update_kv"))
        );
        cx.update(|cx| {
            let toasts = app
                .toasts
                .read(cx)
                .iter()
                .map(|t| (t.kind, t.description.to_string()))
                .collect::<Vec<_>>();
            assert_eq!(
                toasts,
                [
                    (ToastKind::Error, "Failed to update yt-dlp.".to_string()),
                    (ToastKind::Error, "An update is already running".to_string())
                ]
            );
        });
    }

    /// Starting downloads with default folders could put files in the wrong place.
    #[gpui_kit::test]
    fn nothing_starts_when_the_saved_data_is_unreadable(cx: &mut TestAppContext) {
        let backend = FakeBackend::new(loaded());
        *backend.loaded.borrow_mut() = Err("disk error".into());
        let app = start_with(&backend, Environment::test(), false, cx);
        assert_eq!(backend.calls(), ["launch", "load"]);
        cx.update(|cx| {
            assert_eq!(
                app.toasts.read(cx).iter().next().unwrap().description,
                "disk error"
            )
        });
    }

    #[gpui_kit::test]
    fn the_desktop_can_show_and_quit_the_app(cx: &mut TestAppContext) {
        let backend = FakeBackend::new(loaded());
        start_with(&backend, Environment::test(), true, cx);
        let (sender, requests) = futures::channel::mpsc::unbounded();
        cx.update(|cx| listen_to_desktop(requests, cx)).detach();
        sender.unbounded_send(DesktopRequest::Show).unwrap();
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 1);
        sender.unbounded_send(DesktopRequest::Quit).unwrap();
        cx.run_until_parked();
        assert_eq!(cx.update(|cx| quit_stage(cx)), Quit::Done);
    }

    /// GNOME on Wayland doesn't draw frames.
    #[cfg(target_os = "linux")]
    #[gpui_kit::test]
    fn the_title_bar_closes_the_window(cx: &mut TestAppContext) {
        let (backend, _) = start_app(quits_on_close(), cx);
        let window = cx.windows()[0];
        VisualTestContext::from_window(window, cx).update(|window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("titlebar-close").is_none(),
                "the system already draws a frame"
            );
        });
        cx.simulate_window_decorations_change(
            window,
            Decorations::Client {
                tiling: Tiling::default(),
            },
        );
        VisualTestContext::from_window(window, cx).update(|window, cx| {
            window.render_frame(cx);
            window.click("titlebar-close", cx);
        });
        cx.run_until_parked();
        assert!(cx.windows().is_empty());
        assert_eq!(backend.calls().last().unwrap(), "shutdown");
    }
}

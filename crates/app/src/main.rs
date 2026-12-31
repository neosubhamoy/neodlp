// No console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use futures::channel::mpsc;
use gpui_kit::QuitMode;
use neodlp_app::assets::Assets;
use neodlp_app::backend::CoreBackend;
use neodlp_app::lifecycle::{self, DesktopRequest};
use neodlp_app::services::single_instance::{self, Launch};
use neodlp_app::services::tray::Tray;
use neodlp_app::services::{autostart, package, raise};
use neodlp_app::state::{AppState, Environment};
use neodlp_app::{bridge, theme, window};
use neodlp_core::app::{Core, CorePaths, open_database};
use neodlp_core::events::EventReceiver;
use neodlp_core::logs;
use neodlp_core::paths::AppPaths;
use neodlp_core::settings;
use neodlp_core::sidecar::Launcher;
use neodlp_core::tools::ytdlp::Platform;
use std::cell::RefCell;
use std::rc::Rc;
use tokio::runtime::Runtime;

fn main() {
    // Apps started from the desktop don't get the shell's PATH. Must happen before any thread starts.
    let _ = fix_path_env::fix();

    let (requests, desktop) = mpsc::unbounded();
    let second_launch = requests.clone();
    let instance = single_instance::claim(move || {
        let _ = second_launch.unbounded_send(DesktopRequest::Show);
    });
    let Launch::First(_instance) = instance else {
        return;
    };

    let app = gpui_platform::application()
        .with_assets(Assets)
        // The app lives on in the tray.
        .with_quit_mode(QuitMode::Explicit);

    let runtime = Runtime::new().expect("the Tokio runtime can't start");
    let backend = match start_backend(&runtime) {
        Ok(Some(backend)) => backend,
        // The system started it, but the user has turned that off.
        Ok(None) => return,
        Err(e) => {
            log::error!("NeoDLP can't start: {e}");
            app.run(move |cx| {
                theme::init(cx);
                window::show_startup_error(e, cx);
            });
            return;
        }
    };

    let hidden = single_instance::is_hidden();
    let tray = Rc::new(RefCell::new(None));
    let tray_slot = tray.clone();
    // macOS: a click on the Dock icon.
    app.on_reopen(lifecycle::show_window);
    app.run(move |cx| {
        let (backend, events, flatpak) = backend;
        let environment = Environment {
            platform: Platform::current(),
            flatpak,
            appimage: std::env::var_os("APPIMAGE").is_some(),
            version: neodlp_core::app_version(),
        };
        AppState::install(Rc::new(backend), environment, cx);
        theme::install(cx);
        window::bind_keys(cx);
        bridge::listen(events, cx).detach();
        lifecycle::listen_to_desktop(desktop, cx).detach();
        match Tray::new(requests, flatpak) {
            Ok(icon) => *tray_slot.borrow_mut() = Some(icon),
            Err(e) => log::warn!("Could not create the tray icon: {e}"),
        }
        #[cfg(target_os = "macos")]
        lifecycle::set_app_menu(cx);
        lifecycle::start(hidden, cx);
        lifecycle::set_raise(raise::raise, cx);
    });
    // Windows keeps showing the icon of a program that ends without removing it.
    drop(tray);
}

/// Nothing if the app isn't wanted now.
fn start_backend(runtime: &Runtime) -> Result<Option<(CoreBackend, EventReceiver, bool)>, String> {
    let paths = AppPaths::current()?;
    logs::init(&paths.log_dir);
    let launcher = Launcher::for_current_app(paths.data_dir.clone())
        .map_err(|e| format!("Could not find the app's own folder: {e}"))?;
    let flatpak = launcher.is_flatpak();
    let _guard = runtime.enter();
    let database = runtime.block_on(open_database(&paths.config_dir))?;
    if autostart::is_autostart() {
        let saved = runtime.block_on(settings::store(database.clone()).load());
        if !autostart::is_wanted(&saved.map_err(|e| e.to_string())) {
            log::info!("NeoDLP doesn't start with the system, as the settings ask");
            return Ok(None);
        }
    }
    let core_paths = CorePaths {
        config_dir: paths.config_dir.clone(),
        resource_dir: paths.resource_dir.clone(),
        home_dir: paths.home_dir.clone(),
        cache_dir: paths.cache_dir.clone(),
        extension_config: paths.extension_config.clone(),
    };
    let (core, events) = Core::new(core_paths, launcher, database);
    Ok(Some((
        CoreBackend::new(core, runtime.handle().clone(), &paths, package::current()),
        events,
        flatpak,
    )))
}

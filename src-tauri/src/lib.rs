// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
mod downloader;
#[cfg(target_os = "linux")]
pub mod linux_graphics;
mod tools;
use base64::{engine::general_purpose::STANDARD, Engine};
use downloader::commands::{LogEvent, RemovedEvent, LOG_EVENT, PROGRESS_EVENT, REMOVED_EVENT, STATE_EVENT};
use log::{error, info};
use neodlp_core::app::{lazy_database, Core, CorePaths};
use neodlp_core::config::{get_config_path, Config};
use neodlp_core::events::{CoreEvent, EventReceiver};
use neodlp_core::sidecar::{is_flatpak as running_in_flatpak, Launcher};
use neodlp_core::websocket::{WsStatus, WEBSOCKET_STATE_EVENT};
use serde::Serialize;
use std::{
    collections::{hash_map::DefaultHasher, HashMap},
    env, fs,
    hash::{Hash, Hasher},
    sync::Mutex as StdMutex,
};
use tauri::{
    menu::{Menu, MenuItem},
    path::BaseDirectory,
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, State,
};
use tauri_plugin_opener::OpenerExt;
use tools::commands::POT_STATE_EVENT;

struct ImageCache(StdMutex<HashMap<String, String>>);

fn emit<S: Serialize + Clone>(app: &AppHandle, event: &str, payload: S) {
    if let Err(e) = app.emit(event, payload) {
        log::warn!("Could not emit {event}: {e}");
    }
}

/// Passes everything the backend reports on to the webview, in order.
async fn forward_events(app: AppHandle, mut events: EventReceiver) {
    while let Some(event) = events.recv().await {
        match event {
            CoreEvent::DownloadState(state) => emit(&app, STATE_EVENT, state),
            CoreEvent::Progress(progress) => emit(&app, PROGRESS_EVENT, progress),
            CoreEvent::Removed(id) => emit(&app, REMOVED_EVENT, RemovedEvent { download_id: &id }),
            CoreEvent::Log { level, source, message } => {
                emit(&app, LOG_EVENT, LogEvent { level, source: &source, message: &message })
            }
            CoreEvent::PotState(status) => emit(&app, POT_STATE_EVENT, status),
            CoreEvent::WsState(status) => emit(&app, WEBSOCKET_STATE_EVENT, status),
            // Only the new app has them.
            CoreEvent::Integration(_) => {}
            CoreEvent::ExtensionRequest { request, .. } => emit(&app, "websocket-message", request),
        }
    }
}

#[tauri::command]
async fn get_websocket_status(core: State<'_, Core>) -> Result<WsStatus, String> {
    Ok(core.extension.status().await)
}

#[tauri::command]
async fn start_websocket_server(core: State<'_, Core>) -> Result<WsStatus, String> {
    core.extension.start().await
}

#[tauri::command]
async fn stop_websocket_server(core: State<'_, Core>) -> Result<WsStatus, String> {
    core.extension.stop().await
}

#[tauri::command]
async fn get_config(core: State<'_, Core>) -> Result<Config, String> {
    Ok(core.extension.config().await)
}

#[tauri::command]
fn get_config_file_path() -> Result<String, String> {
    match get_config_path() {
        Some(path) => Ok(path.to_string_lossy().into_owned()),
        None => Err("Could not determine config path".to_string()),
    }
}

#[tauri::command]
fn is_flatpak() -> bool {
    running_in_flatpak()
}

#[tauri::command]
fn get_appimage_path() -> Option<String> {
    std::env::var("APPDIR").ok()
}

/// Changes the port. Whether the server runs is kept as it is (only `port` is read from
/// `new_config`); use start/stop for that.
#[tauri::command]
async fn update_config(new_config: Config, core: State<'_, Core>) -> Result<Config, String> {
    core.extension.set_port(new_config.port).await
}

#[tauri::command]
async fn reset_config(core: State<'_, Core>) -> Result<Config, String> {
    core.extension.reset().await
}

#[tauri::command]
async fn send_to_extension(message: String, core: State<'_, Core>) -> Result<(), String> {
    core.extension.send(message).await
}

#[tauri::command]
async fn receive_frontend_response(response: String, core: State<'_, Core>) -> Result<(), String> {
    core.extension.respond(response).await
}

#[tauri::command]
async fn kill_all_process(pid: i32) -> Result<(), String> {
    let pid = u32::try_from(pid).map_err(|_| format!("Invalid process id: {pid}"))?;
    neodlp_core::downloader::process::kill_process_tree(pid)
}

#[tauri::command]
async fn fetch_image(
    app_handle: tauri::AppHandle,
    cache: State<'_, ImageCache>,
    url: String,
) -> Result<String, String> {
    // Check if image is already cached (acquire and release lock quickly)
    let cached_path = {
        let cache_map = cache.0.lock().unwrap();
        cache_map.get(&url).cloned()
    };

    if let Some(local_path) = cached_path {
        return Ok(local_path);
    }

    // Download image (no lock held during network operations)
    let response = reqwest::get(&url).await.map_err(|e| e.to_string())?;

    let bytes = response.bytes().await.map_err(|e| e.to_string())?;

    // Generate path for caching
    let app_dir = app_handle
        .path()
        .app_cache_dir()
        .map_err(|_| "Failed to get cache dir".to_string())?
        .join("thumbnails");

    fs::create_dir_all(&app_dir).map_err(|e| e.to_string())?;

    // Create filename from URL hash
    let mut hasher = DefaultHasher::new();
    url.hash(&mut hasher);
    let hash = hasher.finish();

    let file_name = format!("thumb_{}.jpg", hash);
    let file_path = app_dir.join(&file_name);

    fs::write(&file_path, &bytes).map_err(|e| e.to_string())?;

    // Instead of file://, use a data URI
    let image_data = STANDARD.encode(&bytes);
    let local_path = format!("data:image/jpeg;base64,{}", image_data);

    // Cache the URL to path mapping (acquire lock again briefly)
    {
        let mut cache_map = cache.0.lock().unwrap();
        cache_map.insert(url, local_path.clone());
    }

    Ok(local_path)
}

#[tauri::command]
async fn open_file_with_app(
    app_handle: tauri::AppHandle,
    file_path: String,
    app_name: Option<String>,
) -> Result<(), String> {
    if let Some(name) = &app_name {
        if name == "explorer" {
            info!("Revealing file: {} in explorer", file_path);
            return app_handle
                .opener()
                .reveal_item_in_dir(file_path)
                .map_err(|e| {
                    error!("Failed to reveal file in explorer: {}", e);
                    e.to_string()
                });
        }
        info!("Opening file: {} with app: {}", file_path, name);
    } else {
        info!("Opening file: {} with default app", file_path);
    }

    app_handle
        .opener()
        .open_path(file_path, app_name)
        .map_err(|e| {
            error!("Failed to open file: {}", e);
            e.to_string()
        })
}

#[tauri::command]
async fn open_link_with_app(
    app_handle: tauri::AppHandle,
    url: String,
    app_name: Option<String>,
) -> Result<(), String> {
    if let Some(name) = &app_name {
        info!("Opening link: {} with app: {}", url, name);
    } else {
        info!("Opening link: {} with default app", url);
    }

    app_handle
        .opener()
        .open_url(url, app_name)
        .map_err(|e| {
            error!("Failed to open link: {}", e);
            e.to_string()
        })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub async fn run() {
    let _ = fix_path_env::fix();
    let migrations = neodlp_core::migrations::get_migrations()
        .into_iter()
        .map(|m| tauri_plugin_sql::Migration {
            version: m.version,
            description: m.description,
            sql: m.sql,
            kind: tauri_plugin_sql::MigrationKind::Up,
        })
        .collect();

    let args: Vec<String> = env::args().collect();
    let start_hidden = args.contains(&"--hidden".to_string());

    tauri::Builder::default()
        .plugin(tauri_plugin_log::Builder::new()
            .level(log::LevelFilter::Info)
            .max_file_size(5_242_880) /* in bytes = 5MB */
            .build(),
        )
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // Focus the main window when attempting to launch another instance
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_sql::Builder::default()
            .add_migrations("sqlite:database.db", migrations)
            .build(),
        )
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_notification::init())
        .manage(ImageCache(StdMutex::new(HashMap::new())))
        .setup(move |app| {
            // The SQL plugin has already created and migrated `database.db` in the app config dir
            // (it runs during plugin setup), so open that same file. The pool connects lazily, which
            // lets the manager be registered before any command can run.
            let config_dir = app
                .path()
                .app_config_dir()
                .map_err(|e| format!("Failed to resolve the app config dir: {}", e))?;
            let launcher = Launcher::for_current_app(app.path().data_dir().unwrap_or_default())
                .map_err(|e| format!("Failed to locate the app's executable: {}", e))?;
            let pool = lazy_database(&config_dir);
            let paths = CorePaths {
                config_dir,
                resource_dir: app.path().resource_dir()?,
                home_dir: app.path().home_dir()?,
                cache_dir: app.path().app_cache_dir()?,
                extension_config: get_config_path().ok_or("Could not determine config path")?,
            };
            let (core, events) = Core::new(paths, launcher, pool);
            app.manage(core.clone());
            tauri::async_runtime::spawn(forward_events(app.handle().clone(), events));
            tauri::async_runtime::spawn(async move { core.launch().await });

            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)
                .map_err(|e| format!("Failed to create quit menu item: {}", e))?;
            let show = MenuItem::with_id(app, "show", "Show NeoDLP", true, None::<&str>)
                .map_err(|e| format!("Failed to create show menu item: {}", e))?;
            let menu = Menu::with_items(app, &[&show, &quit])
                .map_err(|e| format!("Failed to create menu: {}", e))?;
            let tray = TrayIconBuilder::with_id("main")
                .icon(app.default_window_icon().unwrap().clone())
                .menu(&menu)
                .tooltip("NeoDLP")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
                    }
                    "quit" => {
                        let app_handle = app.clone();
                        tauri::async_runtime::spawn(async move {
                            app_handle.state::<Core>().shutdown().await;
                            app_handle.exit(0);
                        });
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
                    }
                })
                .build(app)
                .map_err(|e| format!("Failed to create tray: {}", e))?;

            // Fix tray icon in sandboxed environments (e.g., Flatpak)
            // libappindicator uses the full path of the icon in dbus messages,
            // so the path needs to be accessible from both the host and the sandbox.
            // The default /tmp path doesn't work across sandbox boundaries.
            if let Ok(local_data_path) = app
                .path()
                .resolve("tray-icon", BaseDirectory::AppLocalData)
            {
                let _ = fs::create_dir_all(&local_data_path);
                let _ = tray.set_temp_dir_path(Some(local_data_path));
                // Re-set the icon so it gets written to the new temp dir path
                let _ = tray.set_icon(Some(app.default_window_icon().unwrap().clone()));
            }

            app.manage(tray);

            let window = app.get_webview_window("main").unwrap();
            if !start_hidden {
                window.show().unwrap();
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            kill_all_process,
            fetch_image,
            open_file_with_app,
            open_link_with_app,
            downloader::commands::fetch_video_metadata,
            downloader::commands::cancel_metadata_fetch,
            downloader::commands::start_download,
            downloader::commands::pause_download,
            downloader::commands::resume_download,
            downloader::commands::cancel_download,
            downloader::commands::list_download_states,
            downloader::commands::set_download_paths,
            downloader::commands::shutdown_downloads,
            send_to_extension,
            receive_frontend_response,
            get_config,
            update_config,
            reset_config,
            get_config_file_path,
            start_websocket_server,
            stop_websocket_server,
            get_websocket_status,
            is_flatpak,
            get_appimage_path,
            tools::commands::stop_pot_server,
            tools::commands::sync_pot_server,
            tools::commands::get_pot_status,
            tools::commands::get_ytdlp_version,
            tools::commands::update_ytdlp,
            tools::commands::register_macos,
            tools::commands::register_linux
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            // Child processes outlive their parent, so stop the POT server explicitly.
            if let tauri::RunEvent::Exit = event {
                if let Some(core) = app.try_state::<Core>() {
                    core.pot.shutdown();
                }
            }
        });
}

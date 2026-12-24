//! What the settings page shows and is busy with. It outlives the window.

use crate::settings::{failed, save, save_then, sync_pot};
use crate::state::{AppState, ToastKind};
use gpui_kit::{App, Context};
use neodlp_core::links::Browser;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AppTab {
    #[default]
    General,
    Appearance,
    Filesystem,
    Formats,
    Embedding,
    Network,
    Cookies,
    Sponsorblock,
    Delay,
    Potoken,
    Notifications,
    Commands,
    Debug,
    Info,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ExtensionTab {
    #[default]
    Install,
    Port,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerAction {
    Starting,
    Stopping,
}

#[derive(Debug, Default)]
pub struct SettingsView {
    /// Shows the browser extension's settings instead of the app's.
    pub extension: bool,
    pub app_tab: AppTab,
    pub extension_tab: ExtensionTab,
    pub changing_pot_port: bool,
    pub changing_extension_port: bool,
    pub server_action: Option<ServerAction>,
}

/// Changes what the page shows.
pub fn show(change: impl FnOnce(&mut SettingsView), cx: &mut App) {
    let view = AppState::get(cx).settings_view;
    view.update(cx, |view, cx: &mut Context<SettingsView>| {
        change(view);
        cx.notify();
    });
}

/// Saves the port and moves the PO-token server to it if it runs.
pub fn change_pot_port(port: u16, cx: &mut App) {
    show(|view| view.changing_pot_port = true, cx);
    let done = move |saved: bool, cx: &mut App| {
        if !saved {
            show(|view| view.changing_pot_port = false, cx);
            return;
        }
        let syncing = sync_pot(cx);
        cx.spawn(async move |cx| {
            let result = syncing.await;
            cx.update(|cx| {
                show(|view| view.changing_pot_port = false, cx);
                let app = AppState::get(cx);
                match result {
                    Ok(()) => app.toast(
                        ToastKind::Success,
                        "POT Server Port updated",
                        format!("PO Token Server Port changed to {port}"),
                        cx,
                    ),
                    Err(e) => {
                        app.toast(ToastKind::Error, "Failed to change POT Server Port", e, cx)
                    }
                }
            });
        })
        .detach();
    };
    save_then(move |s| s.downloads.pot_server_port = port, done, cx);
}

pub fn change_extension_port(port: u16, cx: &mut App) {
    show(|view| view.changing_extension_port = true, cx);
    let app = AppState::get(cx);
    let changing = app.backend.set_extension_port(port);
    cx.spawn(async move |cx| {
        let result = changing.await;
        cx.update(|cx| {
            show(|view| view.changing_extension_port = false, cx);
            match result {
                Ok(()) => {
                    save(move |s| s.websocket_port = port, cx);
                    app.toast(
                        ToastKind::Success,
                        "Websocket port updated",
                        format!("Websocket port changed to {port}"),
                        cx,
                    );
                }
                Err(e) => failed(&app, "Failed to change websocket port", e, cx),
            }
        });
    })
    .detach();
}

pub fn start_server(cx: &mut App) {
    show(|view| view.server_action = Some(ServerAction::Starting), cx);
    let app = AppState::get(cx);
    let starting = app.backend.start_extension_server();
    cx.spawn(async move |cx| {
        let result = starting.await;
        cx.update(|cx| {
            show(|view| view.server_action = None, cx);
            match result {
                Ok(status) => app.toast(
                    ToastKind::Success,
                    "Websocket server started",
                    format!("Websocket server is running on port {}.", status.port),
                    cx,
                ),
                Err(e) => failed(&app, "Failed to start websocket server", e, cx),
            }
        });
    })
    .detach();
}

pub fn stop_server(cx: &mut App) {
    show(|view| view.server_action = Some(ServerAction::Stopping), cx);
    let app = AppState::get(cx);
    let stopping = app.backend.stop_extension_server();
    cx.spawn(async move |cx| {
        let result = stopping.await;
        cx.update(|cx| {
            show(|view| view.server_action = None, cx);
            match result {
                Ok(()) => app.toast(
                    ToastKind::Success,
                    "Websocket server stopped",
                    "The browser extension can't reach NeoDLP until the server is started again.",
                    cx,
                ),
                Err(e) => failed(&app, "Failed to stop websocket server", e, cx),
            }
        });
    })
    .detach();
}

/// Opens the store of the browser that the extension is for.
pub fn open_in(browser: Browser, url: &'static str, cx: &mut App) {
    let app = AppState::get(cx);
    // The sandbox can't start other programs.
    if app.environment.flatpak {
        cx.open_url(url);
        let description = "Opening link with default app.";
        app.toast(ToastKind::Info, "Opening link", description, cx);
        return;
    }
    let opening = app.backend.open_in(browser, url);
    let name = browser.name();
    cx.spawn(async move |cx| {
        let result = opening.await;
        cx.update(|cx| match result {
            Ok(()) => app.toast(
                ToastKind::Info,
                "Opening link",
                format!("Opening link with {name}."),
                cx,
            ),
            Err(e) => {
                log::warn!("Could not open {url} in {name}: {e}");
                app.toast(
                    ToastKind::Error,
                    "Failed to open link",
                    format!("{name} could not be started. Make sure it is installed."),
                    cx,
                )
            }
        });
    })
    .detach();
}

/// Deletes what paused, canceled and failed downloads left behind.
pub fn clean_temporary(cx: &mut App) {
    let app = AppState::get(cx);
    let cleaning = app.backend.clean_temporary();
    cx.spawn(async move |cx| {
        let result = cleaning.await;
        cx.update(|cx| match result {
            Ok(0) => app.toast(
                ToastKind::Info,
                "No Temporary Downloads",
                "There are no temporary downloads to clean up.",
                cx,
            ),
            Ok(_) => app.toast(
                ToastKind::Success,
                "Temporary Downloads Cleaned",
                "All temporary downloads have been successfully cleaned up.",
                cx,
            ),
            Err(e) => failed(&app, "Temporary Downloads Cleanup Failed", e, cx),
        });
    })
    .detach();
}

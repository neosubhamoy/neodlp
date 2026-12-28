//! What the settings page shows and is busy with. It outlives the window.

use crate::backend::Reply;
use crate::settings::{failed, save, save_then, sync_pot};
use crate::state::{AppState, ToastKind};
use gpui_kit::{App, Context};
use neodlp_core::downloader::manager::LogLevel;
use neodlp_core::integrations::Integration;
use neodlp_core::links::Browser;
use neodlp_core::websocket::WsStatus;
use std::collections::HashMap;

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

/// The ways for other programs to use the app. Each has a tab and a server of its own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Server {
    /// The browser extension.
    #[default]
    Extension,
    Api,
    Mcp,
}

impl Server {
    pub const ALL: [Self; 3] = [Self::Extension, Self::Api, Self::Mcp];

    /// All but the extension, which has its own protocol.
    pub fn integration(self) -> Option<Integration> {
        match self {
            Self::Extension => None,
            Self::Api => Some(Integration::Api),
            Self::Mcp => Some(Integration::Mcp),
        }
    }

    pub fn name(self) -> &'static str {
        self.integration()
            .map_or("Websocket server", Integration::name)
    }

    /// `None` until it has reported.
    pub fn status(self, cx: &App) -> Option<&WsStatus> {
        let tools = cx.global::<AppState>().tools.read(cx);
        match self.integration() {
            None => tools.extension_server.as_ref(),
            Some(integration) => Some(&tools.integrations.get(&integration)?.status),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerAction {
    Starting,
    Stopping,
    ChangingPort,
    RenewingToken,
}

#[derive(Debug, Default)]
pub struct SettingsView {
    /// Shows the integrations instead of the app's settings.
    pub integrations: bool,
    pub app_tab: AppTab,
    pub integration_tab: Server,
    pub changing_pot_port: bool,
    pub server_actions: HashMap<Server, ServerAction>,
}

impl SettingsView {
    pub fn action(&self, server: Server) -> Option<ServerAction> {
        self.server_actions.get(&server).copied()
    }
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

/// Does something with a server, during which nothing else can be done with it.
fn with_server<T: 'static>(
    server: Server,
    action: ServerAction,
    work: Reply<Result<T, String>>,
    then: impl FnOnce(Result<T, String>, &AppState, &mut App) + 'static,
    cx: &mut App,
) {
    show(
        |view| {
            view.server_actions.insert(server, action);
        },
        cx,
    );
    let app = AppState::get(cx);
    cx.spawn(async move |cx| {
        let result = work.await;
        cx.update(|cx| {
            show(
                |view| {
                    view.server_actions.remove(&server);
                },
                cx,
            );
            then(result, &app, cx);
        });
    })
    .detach();
}

pub fn change_port(server: Server, port: u16, cx: &mut App) {
    let backend = AppState::get(cx).backend;
    let (work, titles) = match server.integration() {
        None => (
            backend.set_extension_port(port),
            ["Websocket port updated", "Failed to change websocket port"],
        ),
        Some(integration) => (
            backend.set_integration_port(integration, port),
            ["Port updated", "Failed to change the port"],
        ),
    };
    let then = move |result, app: &AppState, cx: &mut App| match result {
        Ok(()) => {
            // The other servers keep theirs elsewhere.
            if server == Server::Extension {
                save(move |s| s.websocket_port = port, cx);
            }
            let text = match server {
                Server::Extension => format!("Websocket port changed to {port}"),
                _ => format!("The {} now uses port {port}", server.name()),
            };
            app.toast(ToastKind::Success, titles[0], text, cx);
        }
        Err(e) => failed(app, titles[1], e, cx),
    };
    with_server(server, ServerAction::ChangingPort, work, then, cx);
}

pub fn start_server(server: Server, cx: &mut App) {
    let backend = AppState::get(cx).backend;
    let work = match server.integration() {
        None => backend.start_extension_server(),
        Some(integration) => backend.start_integration(integration),
    };
    let then = move |result: Result<WsStatus, String>, app: &AppState, cx: &mut App| {
        let name = server.name();
        match result {
            Ok(status) => {
                let text = format!("{name} is running on port {}.", status.port);
                app.toast(ToastKind::Success, format!("{name} started"), text, cx);
            }
            Err(e) => server_failed(app, format!("Failed to start {name}"), e, cx),
        }
    };
    with_server(server, ServerAction::Starting, work, then, cx);
}

pub fn stop_server(server: Server, cx: &mut App) {
    let backend = AppState::get(cx).backend;
    let work = match server.integration() {
        None => backend.stop_extension_server(),
        Some(integration) => backend.stop_integration(integration),
    };
    let then = move |result, app: &AppState, cx: &mut App| {
        let name = server.name();
        let who = match server {
            Server::Extension => "The browser extension",
            Server::Api => "Other programs",
            Server::Mcp => "AI agents",
        };
        match result {
            Ok(()) => {
                let text = format!("{who} can't reach NeoDLP until the server is started again.");
                app.toast(ToastKind::Success, format!("{name} stopped"), text, cx);
            }
            Err(e) => server_failed(app, format!("Failed to stop {name}"), e, cx),
        }
    };
    with_server(server, ServerAction::Stopping, work, then, cx);
}

fn server_failed(app: &AppState, title: String, error: String, cx: &mut App) {
    app.log(LogLevel::Error, "NEODLP", format!("{title}: {error}"), cx);
    app.toast(ToastKind::Error, title, error, cx);
}

pub fn renew_token(server: Server, integration: Integration, cx: &mut App) {
    let work = AppState::get(cx).backend.renew_token(integration);
    let then = |result, app: &AppState, cx: &mut App| match result {
        Ok(()) => {
            let text = "Give it to the programs you use. The old one no longer works.";
            app.toast(ToastKind::Success, "New token created", text, cx);
        }
        Err(e) => failed(app, "Failed to save the new token", e, cx),
    };
    with_server(server, ServerAction::RenewingToken, work, then, cx);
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

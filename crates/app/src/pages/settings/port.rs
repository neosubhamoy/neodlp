use super::field::{Access, FormField, Submitted, form_field, form_row};
use super::potoken::change_label;
use super::rows::{section, settings, watch};
use super::state::{Server, ServerAction, change_port};
use crate::state::AppState;
use crate::ui::button::Button;
use crate::ui::theme::UiTheme;
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Entity, Subscription, Window};
use neodlp_core::integrations::Integration;
use neodlp_core::logic::validate::{API_PORT, MCP_PORT, Number, WEBSOCKET_PORT};

/// Where one of the servers for other programs can be reached.
pub struct Port {
    server: Server,
    port: Entity<FormField>,
    _subscriptions: Vec<Subscription>,
}

/// The server knows better than the settings, which only follow it.
pub fn current(server: Server, cx: &App) -> u16 {
    let saved = || default(server, cx);
    server.status(cx).map_or_else(saved, |status| status.port)
}

fn default(server: Server, cx: &App) -> u16 {
    server.integration().map_or_else(
        || settings(cx).websocket_port,
        |integration| integration.default_port(),
    )
}

fn limits(server: Server) -> &'static Number {
    match server {
        Server::Extension => &WEBSOCKET_PORT,
        Server::Api => &API_PORT,
        Server::Mcp => &MCP_PORT,
    }
}

impl Port {
    pub fn new(server: Server, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let port = cx.new(|cx| {
            type Parts = (&'static str, fn(&App) -> String, fn(&str) -> Option<String>);
            let (id, saved, check): Parts = match server {
                Server::Extension => (
                    "extension-port",
                    |cx| current(Server::Extension, cx).to_string(),
                    |text| WEBSOCKET_PORT.check(text).err(),
                ),
                Server::Api => (
                    "api-port",
                    |cx| current(Server::Api, cx).to_string(),
                    |text| API_PORT.check(text).err(),
                ),
                Server::Mcp => (
                    "mcp-port",
                    |cx| current(Server::Mcp, cx).to_string(),
                    |text| MCP_PORT.check(text).err(),
                ),
            };
            let name = limits(server).name;
            FormField::new(id, name, "Enter port", saved, check, window, cx).number()
        });
        let mut subscriptions = watch(cx);
        subscriptions.extend([
            cx.observe(&port, |_, _, cx| cx.notify()),
            cx.subscribe(&port, |this, _, _: &Submitted, cx| this.save(cx)),
        ]);
        Self {
            server,
            port,
            _subscriptions: subscriptions,
        }
    }

    /// The new port, if it can be changed now.
    fn new_port(&self, cx: &App) -> Option<u16> {
        let view = AppState::get(cx).settings_view;
        let view = view.read(cx);
        let busy = view.action(self.server).is_some();
        let field = self.port.read(cx);
        let port = limits(self.server).check(&field.text(cx)).ok()?;
        (!busy && field.can_save(cx)).then_some(port as u16)
    }

    fn save(&self, cx: &mut Context<Self>) {
        if let Some(port) = self.new_port(cx) {
            change_port(self.server, port, cx);
        }
    }
}

impl Render for Port {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = AppState::get(cx).settings_view;
        let changing = view.read(cx).action(self.server) == Some(ServerAction::ChangingPort);
        let theme = UiTheme::read(cx).clone();
        let change = Button::new(match self.server {
            Server::Extension => "change-extension-port",
            Server::Api => "change-api-port",
            Server::Mcp => "change-mcp-port",
        })
        .disabled(self.new_port(cx).is_none())
        .map(|button| change_label(button, changing, &theme))
        .on_click(cx.listener(|this, _, _, cx| this.save(cx)));
        let access = Access {
            disabled: changing,
            ..Default::default()
        };
        let (description, default) = match self.server.integration() {
            None => ("Change extension websocket server port", 53511),
            Some(Integration::Api) => ("Change the port of the HTTP API", 53512),
            Some(Integration::Mcp) => ("Change the port of the MCP server", 53513),
        };
        section(limits(self.server).name, description, cx).child(form_row(
            [form_field(
                &self.port,
                Some(format!(
                    "(Current: {}) (Default: {default}, Range: 50000-60000)",
                    current(self.server, cx)
                )),
                self.port.read(cx).error(cx),
                access,
                cx,
            )],
            change,
            cx,
        ))
    }
}

//! What a program needs to connect to the HTTP API or the MCP server: where it is, the token, and
//! examples to copy.

use super::cards::server_state;
use super::port::{Port, current};
use super::rows::{Tone, panel, section, server_line, status_line, switch_row, watch};
use super::state::{Server, ServerAction, renew_token, start_server, stop_server};
use crate::frame::HOMEPAGE;
use crate::state::AppState;
use crate::ui::alert_dialog::alert_dialog_with;
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::dialog::DialogHandle;
use crate::ui::theme::{UiTheme, primitives::text};
use crate::widgets::question::question;
use crate::widgets::sponsored;
use gpui_icons::LucideIcon;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClipboardItem, Context, Div, Entity, FontFeatures, SharedString, Subscription,
    Task, TestSupportExt as _, Window, div,
};
use neodlp_core::integrations::Integration;
use neodlp_core::sponsored::Slot;
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;

const COPIED: Duration = Duration::from_millis(1500);
const HIDDEN: &str = "••••••••••••••••••••••••";
/// Stands for the token in examples.
const TOKEN: &str = "<token>";
const SKILL: &str = "npx skills add neosubhamoy/neodlp";

/// A text to copy. The ids are for the text and its button.
struct Copied {
    ids: [&'static str; 2],
    name: &'static str,
    text: String,
}

pub struct AccessTab {
    integration: Integration,
    port: Entity<Port>,
    token_shown: bool,
    /// The button whose text was just copied, until the task ends.
    copied: Option<(&'static str, Task<()>)>,
    renew_dialog: DialogHandle,
    _subscriptions: Vec<Subscription>,
}

impl AccessTab {
    pub fn new(integration: Integration, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let server = server(integration);
        Self {
            integration,
            port: cx.new(|cx| Port::new(server, window, cx)),
            token_shown: false,
            copied: None,
            renew_dialog: DialogHandle::new(false),
            _subscriptions: watch(cx),
        }
    }

    /// `None` until the server has reported.
    fn token(&self, cx: &App) -> Option<String> {
        let tools = AppState::get(cx).tools;
        let access = tools.read(cx).integrations.get(&self.integration)?;
        Some(access.token.clone())
    }

    /// With [`TOKEN`] where the token belongs.
    fn examples(&self, address: &str) -> Vec<Copied> {
        let example = |ids, name, text: String| Copied { ids, name, text };
        let header = format!("Authorization: Bearer {TOKEN}");
        match self.integration {
            Integration::Api => {
                let body = r#"{"url": "https://www.youtube.com/watch?v=jNQXAC9IVRw"}"#;
                vec![example(
                    ["api-example", "copy-api-example"],
                    "Start a download with curl",
                    format!("curl {address}/downloads \\\n  -H \"{header}\" \\\n  -d '{body}'"),
                )]
            }
            Integration::Mcp => {
                let config = json!({ "mcpServers": { "neodlp": {
                    "type": "http",
                    "url": address,
                    "headers": { "Authorization": format!("Bearer {TOKEN}") },
                } } });
                vec![
                    example(
                        ["mcp-command", "copy-mcp-command"],
                        "Claude Code",
                        format!(
                            "claude mcp add --transport http neodlp \\\n  {address} \\\n  --header \"{header}\""
                        ),
                    ),
                    example(
                        ["mcp-config", "copy-mcp-config"],
                        "Other agents (the names can differ, see the guide)",
                        format!("{config:#}"),
                    ),
                ]
            }
        }
    }

    fn copy(&mut self, id: &'static str, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        let forget = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED).await;
            let _ = this.update(cx, |this, cx| {
                this.copied = None;
                cx.notify();
            });
        });
        self.copied = Some((id, forget));
        cx.notify();
    }

    fn copy_button(&self, id: &'static str, text: String, cx: &Context<Self>) -> Button {
        let copied = self.copied.as_ref().is_some_and(|(last, _)| *last == id);
        Button::new(id)
            .variant(ButtonVariant::Outline)
            .size(ButtonSize::IconSm)
            .icon(if copied {
                LucideIcon::Check
            } else {
                LucideIcon::Copy
            })
            .aria_label("Copy")
            .on_click(cx.listener(move |this, _, _, cx| this.copy(id, text.clone(), cx)))
    }

    /// The text in a box with a button to copy it. `shown` may leave out what is secret.
    fn line(&self, what: Copied, shown: String, cx: &Context<Self>) -> Div {
        let theme = UiTheme::read(cx);
        let [id, button] = what.ids;
        div()
            .flex()
            .items_start()
            .gap(theme.space(2.))
            .child(
                text::xs(div(), theme)
                    .id(id)
                    .test_support()
                    .aria_label(SharedString::from(shown.clone()))
                    .flex_1()
                    .min_w_0()
                    .px(theme.space(3.))
                    .py(theme.space(2.))
                    .rounded(theme.radius.md)
                    .bg(theme.colors.muted)
                    .font_family(theme.fonts.mono.clone())
                    // They would swallow the space in ` --`.
                    .font_features(without_ligatures())
                    .children(shown.lines().map(|line| div().child(indented(line)))),
            )
            .child(self.copy_button(button, what.text, cx))
    }

    fn token_line(&self, token: Option<String>, cx: &Context<Self>) -> Div {
        let theme = UiTheme::read(cx);
        let api = self.integration == Integration::Api;
        let [id, copy, show, renew] = if api {
            [
                "api-token",
                "copy-api-token",
                "show-api-token",
                "renew-api-token",
            ]
        } else {
            [
                "mcp-token",
                "copy-mcp-token",
                "show-mcp-token",
                "renew-mcp-token",
            ]
        };
        let shown = match &token {
            Some(token) if self.token_shown => token.clone(),
            _ => HIDDEN.into(),
        };
        let what = Copied {
            ids: [id, copy],
            name: "Token",
            text: token.clone().unwrap_or_default(),
        };
        let view = AppState::get(cx).settings_view;
        let busy = view.read(cx).action(server(self.integration)).is_some();
        let dialog = self.renew_dialog.clone();
        let (icon, label) = if self.token_shown {
            (LucideIcon::EyeOff, "Hide")
        } else {
            (LucideIcon::Eye, "Show")
        };
        let buttons = div()
            .flex()
            .gap(theme.space(2.))
            .child(
                Button::new(show)
                    .variant(ButtonVariant::Outline)
                    .size(ButtonSize::Sm)
                    .icon(icon)
                    .label(label)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.token_shown = !this.token_shown;
                        cx.notify();
                    })),
            )
            .child(
                Button::new(renew)
                    .variant(ButtonVariant::Outline)
                    .size(ButtonSize::Sm)
                    .icon(LucideIcon::RefreshCw)
                    .label("New Token")
                    .disabled(token.is_none() || busy)
                    .on_click(move |_, window, cx| dialog.open(window, cx)),
            );
        div()
            .flex()
            .flex_col()
            .gap(theme.space(2.))
            .child(self.line(what, shown, cx))
            .child(buttons)
    }

    fn renew_dialog(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let integration = self.integration;
        let (dialog, ask) = match integration {
            Integration::Api => ("renew-api-dialog", "renew-api"),
            Integration::Mcp => ("renew-mcp-dialog", "renew-mcp"),
        };
        alert_dialog_with(
            dialog,
            &self.renew_dialog,
            move |_, cx| {
                question(
                    ask,
                    "Create a new token?",
                    "Programs with the current token can't connect any more, until you give them \
                     the new one.",
                    "Create",
                    None,
                    None,
                    cx,
                )
            },
            window,
            cx,
        )
        .on_ok(move |_, _, cx| {
            renew_token(server(integration), integration, cx);
            true
        })
        .into_any_element()
    }
}

/// `FontFeatures::disable_ligatures` only turns off one of the two kinds.
fn without_ligatures() -> FontFeatures {
    let off = ["calt", "liga"].map(|feature| (feature.into(), 0));
    FontFeatures(Arc::new(off.into()))
}

/// Spaces at the start of a line would be left out.
fn indented(line: &str) -> SharedString {
    let text = line.trim_start_matches(' ');
    let spaces = "\u{a0}".repeat(line.len() - text.len());
    format!("{spaces}{text}").into()
}

/// Starts and stops a server, at the top of its tab.
fn server_switch(server: Server, cx: &App) -> Div {
    let (id, name) = match server {
        Server::Extension => ("use-extension-server", "Enable Extension Server"),
        Server::Api => ("use-api-server", "Enable HTTP API"),
        Server::Mcp => ("use-mcp-server", "Enable MCP Server"),
    };
    let action = AppState::get(cx).settings_view.read(cx).action(server);
    let status = server.status(cx);
    let on = match action {
        // Shows what was chosen at once.
        Some(ServerAction::Starting) => true,
        Some(ServerAction::Stopping) => false,
        _ => status.is_some_and(|status| status.running),
    };
    let disabled = action.is_some() || !status.is_some_and(|status| status.supported);
    let set = move |on, cx: &mut App| {
        if on {
            start_server(server, cx)
        } else {
            stop_server(server, cx)
        }
    };
    let theme = UiTheme::read(cx);
    switch_row(id, name, on, disabled, set, cx).mb(theme.space(2.))
}

/// How a server is doing and what went wrong, below its switch.
fn server_status(server: Server, cx: &App) -> Div {
    let (id, name) = match server {
        Server::Extension => ("extension-server-status", "NeoDLP Extension Server"),
        Server::Api => ("api-server-status", "NeoDLP API Server"),
        Server::Mcp => ("mcp-server-status", "NeoDLP MCP Server"),
    };
    let action = AppState::get(cx).settings_view.read(cx).action(server);
    let status = server.status(cx);
    let (state, tone) = server_state(status, action);
    let port = status
        .filter(|_| tone == Tone::Good)
        .map(|status| status.port);
    let error = status.and_then(|status| status.error.clone());
    div()
        .child(server_line(id, name, state, tone, port, cx))
        .children(error.map(|error| status_line(cx).child(error)))
}

/// The first section of the extension's tab.
pub fn extension_server(cx: &App) -> Div {
    section(
        "Extension Server",
        "Lets the browser extension use NeoDLP",
        cx,
    )
    .child(server_switch(Server::Extension, cx))
    .child(server_status(Server::Extension, cx))
}

fn server(integration: Integration) -> Server {
    match integration {
        Integration::Api => Server::Api,
        Integration::Mcp => Server::Mcp,
    }
}

impl Render for AccessTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let api = self.integration == Integration::Api;
        let address = self
            .integration
            .address(current(server(self.integration), cx));
        let token = self.token(cx);
        let theme = UiTheme::read(cx).clone();
        let (title, description, guide, page, address_ids) = if api {
            (
                "HTTP API",
                "Lets apps, scripts and extensions on this computer use NeoDLP",
                "api-guide",
                "docs/integrations/api",
                ["api-address", "copy-api-address"],
            )
        } else {
            (
                "MCP Server",
                "Lets AI agents on this computer use NeoDLP",
                "mcp-guide",
                "docs/integrations/mcp",
                ["mcp-address", "copy-mcp-address"],
            )
        };
        let intro = section(title, description, cx)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(server_switch(server(self.integration), cx))
                    .child(
                        Button::new(guide)
                            .variant(ButtonVariant::Outline)
                            .size(ButtonSize::Sm)
                            .icon(LucideIcon::BookOpen)
                            .label("Open Guide")
                            .on_click(move |_, _, cx| cx.open_url(&format!("{HOMEPAGE}/{page}"))),
                    ),
            )
            .child(server_status(server(self.integration), cx));
        let where_it_is = Copied {
            ids: address_ids,
            name: "Address",
            text: address.clone(),
        };
        let small = || {
            text::xs(div(), &theme)
                .mt(theme.space(1.))
                .text_color(theme.colors.muted_foreground)
        };
        let examples = self.examples(&address).into_iter().map(|example| {
            let with = |token: &str| example.text.replace(TOKEN, token);
            let shown = with(
                token
                    .as_deref()
                    .filter(|_| self.token_shown)
                    .unwrap_or(HIDDEN),
            );
            let copied = Copied {
                ids: example.ids,
                name: example.name,
                text: with(token.as_deref().unwrap_or_default()),
            };
            div()
                .flex()
                .flex_col()
                .gap(theme.space(1.))
                .pt(theme.space(1.))
                .child(small().child(copied.name))
                .child(self.line(copied, shown, cx))
        });
        let examples: Vec<_> = examples.collect();
        let skill = Copied {
            ids: if api {
                ["api-skill", "copy-api-skill"]
            } else {
                ["mcp-skill", "copy-mcp-skill"]
            },
            name: "Skill",
            text: SKILL.into(),
        };
        let sections = [
            intro,
            section("Address", "Where programs can reach it", cx).child(self.line(
                where_it_is,
                address,
                cx,
            )),
            section(
                "Token",
                "Whoever has it can start downloads and delete downloaded files. Only give it to \
                 programs you trust",
                cx,
            )
            .child(self.token_line(token, cx)),
            section("Connect", "Copying includes the token", cx).children(examples),
            section(
                "Agent Skill",
                "Teaches AI agents to use NeoDLP, with or without MCP",
                cx,
            )
            .child(self.line(skill, SKILL.into(), cx)),
            div().child(self.port.clone()),
        ];
        let sponsored = (!api).then(|| sponsored::card_for(Slot::Mcp, cx)).flatten();
        sponsored::above(sponsored, panel(sections, cx), cx).child(self.renew_dialog(window, cx))
    }
}

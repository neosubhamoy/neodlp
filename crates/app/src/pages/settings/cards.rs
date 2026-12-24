//! The cards above the tabs: yt-dlp and the server for the browser extension.

use super::rows::{select, setting_row, settings, watch};
use super::state::{ServerAction, SettingsView, start_server, stop_server};
use crate::lifecycle::update_ytdlp;
use crate::state::AppState;
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::card::card;
use crate::ui::select::{Select, SelectState};
use crate::ui::spinner::Spinner;
use crate::ui::theme::{ThemeMode, UiTheme, primitives::text};
use crate::ui::tooltip::{AnchoredTooltip as _, text_tooltip};
use crate::widgets::logo::gradient_icon;
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Div, Entity, Rgba, SharedString, Subscription, TestSupportExt as _, Window, div,
    rgb,
};
use neodlp_core::websocket::WsStatus;

const CHANNELS: [(&str, &str); 2] = [("stable", "Stable"), ("nightly", "Nightly")];
const YTDLP: &str = "https://github.com/yt-dlp/yt-dlp";

pub struct YtDlpCard {
    channel: Entity<SelectState>,
    _subscriptions: Vec<Subscription>,
}

impl YtDlpCard {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (channel, shown) = select(
            &CHANNELS,
            |s| &s.ytdlp_update_channel,
            |s, channel| s.ytdlp_update_channel = channel,
            window,
            cx,
        );
        let mut subscriptions = watch(cx);
        subscriptions.extend(shown);
        Self {
            channel,
            _subscriptions: subscriptions,
        }
    }
}

/// An icon with two lines next to it, and what can be done at the end.
fn layout(icon: LucideIcon, lines: Div, actions: Div, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    card(cx)
        .flex_row()
        .items_center()
        .justify_between()
        .gap(theme.space(4.))
        .p(theme.space(4.))
        .child(
            div()
                .min_w_0()
                .flex()
                .items_center()
                .gap(theme.space(4.))
                .child(gradient_icon(icon, cx))
                .child(lines.flex().flex_col()),
        )
        .child(
            actions
                .flex_none()
                .flex()
                .items_center()
                .gap(theme.space(4.)),
        )
}

impl Render for YtDlpCard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx);
        let app = AppState::get(cx);
        let tools = app.tools.read(cx);
        let auto = settings(cx).ytdlp_auto_update;
        let ongoing = app.downloads.read(cx).ongoing() > 0;
        let updating = tools.updating_ytdlp;
        let version = tools.ytdlp_version.as_deref().unwrap_or("unknown");
        let hover = theme.colors.foreground;
        let title = div()
            .flex()
            .items_center()
            .gap(theme.space(2.))
            .child("YT-DLP")
            .child(
                div()
                    .id("ytdlp-homepage")
                    .test_support()
                    .aria_label("yt-dlp homepage")
                    .group("ytdlp-homepage")
                    .cursor_pointer()
                    .on_click(|_, _, cx| cx.open_url(YTDLP))
                    .child(
                        lucide(LucideIcon::ExternalLink)
                            .size(theme.space(3.))
                            .text_color(theme.colors.muted_foreground)
                            .group_hover("ytdlp-homepage", move |style| style.text_color(hover)),
                    ),
            );
        let lines = div().child(title).child(
            text::xs(div(), theme)
                .text_color(theme.colors.muted_foreground)
                .child(format!("Version: {version}")),
        );
        let update = Button::new("update-ytdlp")
            .disabled(auto || updating || ongoing)
            .map(|button| {
                if updating {
                    let spinner = Spinner::new("updating").color(theme.colors.primary_foreground);
                    button
                        .aria_label("Updating")
                        .child(spinner)
                        .child("Updating")
                } else {
                    button.label("Update")
                }
            })
            .on_click(|_, _, cx| update_ytdlp(cx).detach());
        let actions = div()
            .child(setting_row(
                "ytdlp-auto-update",
                "Auto Update",
                auto,
                false,
                |s, on| s.ytdlp_auto_update = on,
                cx,
            ))
            .child(
                Select::new(&self.channel)
                    .aria_label("Update Channel")
                    .w(theme.space(37.5)),
            )
            .child(update);
        layout(LucideIcon::Terminal, lines, actions, cx)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tone {
    Good,
    Busy,
    Off,
    Bad,
}

impl Tone {
    fn color(self, theme: &UiTheme) -> Rgba {
        let dark = theme.mode == ThemeMode::Dark;
        match self {
            Tone::Good => rgb(if dark { 0x00BC7D } else { 0x009966 }),
            Tone::Busy => rgb(if dark { 0xFE9A00 } else { 0xE17100 }),
            Tone::Off => theme.colors.muted_foreground,
            Tone::Bad => theme.colors.destructive,
        }
    }
}

fn server_state(status: Option<&WsStatus>, view: &SettingsView) -> (String, Tone) {
    let running = status.is_some_and(|status| status.running);
    let (text, tone) = match (view.server_action, status) {
        (Some(ServerAction::Starting), _) => ("Starting...", Tone::Busy),
        (Some(ServerAction::Stopping), _) => ("Stopping...", Tone::Busy),
        _ if view.changing_extension_port && running => ("Restarting...", Tone::Busy),
        (_, None) => ("Checking...", Tone::Busy),
        (_, Some(status)) if status.running => {
            return (format!("Running on Port {}", status.port), Tone::Good);
        }
        (_, Some(status)) if !status.supported => ("Unavailable", Tone::Off),
        (_, Some(status)) if status.error.is_some() => ("Errored", Tone::Bad),
        _ => ("Stopped", Tone::Bad),
    };
    (text.into(), tone)
}

pub fn server_card(cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let app = AppState::get(cx);
    let view = app.settings_view.read(cx);
    let status = app.tools.read(cx).extension_server.as_ref();
    let (text, tone) = server_state(status, view);
    let color = tone.color(theme);
    let error = status.and_then(|status| status.error.clone());
    let state = text::xs(div(), theme)
        .id("extension-server-state")
        .test_support()
        .aria_label(SharedString::from(text.clone()))
        .flex()
        .items_center()
        .gap(theme.space(1.5))
        .text_color(color)
        .child(div().size(theme.space(1.5)).rounded_full().bg(color))
        .child(text)
        .when_some(error, |state, error| {
            state.anchored_tooltip(move |_, cx| text_tooltip(error.clone().into(), cx))
        });
    let action = view.server_action;
    let busy = action.is_some() || view.changing_extension_port;
    let running = status.is_some_and(|status| status.running);
    let supported = status.is_some_and(|status| status.supported);
    // Only one of them at a time. An action keeps its button, even if the server is quicker to
    // report its new state than to answer.
    let stop = match action {
        Some(action) => action == ServerAction::Stopping,
        None => running,
    };
    let button = Button::new("stop-or-start-server");
    let button = match (stop, action.is_some()) {
        (true, true) => working(button, "Stopping", theme.colors.destructive),
        (true, false) => button.icon(LucideIcon::Square).label("Stop"),
        (false, true) => working(button, "Starting", theme.colors.primary_foreground),
        (false, false) => button.icon(LucideIcon::Play).label("Start"),
    };
    let button = if stop {
        button
            .variant(ButtonVariant::Destructive)
            .disabled(busy)
            .on_click(|_, _, cx| stop_server(cx))
    } else {
        button
            .disabled(busy || !supported)
            .on_click(|_, _, cx| start_server(cx))
    };
    let lines = div().child("Extension Websocket Server").child(state);
    layout(LucideIcon::Radio, lines, div().child(button), cx)
}

fn working(button: Button, text: &'static str, color: Rgba) -> Button {
    let spinner = Spinner::new("server-action").color(color);
    button.aria_label(text).child(spinner).child(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_state_is_told_in_a_word() {
        let status = |running, supported, error: Option<&str>| WsStatus {
            running,
            port: 53511,
            enabled: true,
            supported,
            error: error.map(Into::into),
        };
        let mut view = SettingsView::default();
        let text =
            |status: Option<WsStatus>, view: &SettingsView| server_state(status.as_ref(), view).0;
        assert_eq!(text(None, &view), "Checking...");
        assert_eq!(
            text(Some(status(true, true, None)), &view),
            "Running on Port 53511"
        );
        assert_eq!(text(Some(status(false, true, None)), &view), "Stopped");
        assert_eq!(text(Some(status(false, false, None)), &view), "Unavailable");
        assert_eq!(text(Some(status(false, true, Some("e"))), &view), "Errored");
        view.changing_extension_port = true;
        assert_eq!(text(Some(status(true, true, None)), &view), "Restarting...");
        assert_eq!(text(Some(status(false, true, None)), &view), "Stopped");
        view.server_action = Some(ServerAction::Starting);
        assert_eq!(text(Some(status(true, true, None)), &view), "Starting...");
    }
}

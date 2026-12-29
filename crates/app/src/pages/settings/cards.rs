//! The cards above the tabs: yt-dlp, and the servers for other programs.

use super::rows::{Tone, select, setting_row, settings, watch};
use super::state::{Server, ServerAction};
use crate::lifecycle::update_ytdlp;
use crate::state::AppState;
use crate::ui::button::Button;
use crate::ui::card::card;
use crate::ui::select::{Select, SelectState};
use crate::ui::spinner::Spinner;
use crate::ui::theme::{UiTheme, primitives::text};
use crate::widgets::logo::gradient_icon;
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Div, Entity, SharedString, Subscription, TestSupportExt as _, Window, div,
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

/// How a server is doing, in a word.
pub fn server_state(
    status: Option<&WsStatus>,
    action: Option<ServerAction>,
) -> (&'static str, Tone) {
    let running = status.is_some_and(|status| status.running);
    match (action, status) {
        // Before the first report, the app is still starting.
        (Some(ServerAction::Starting), _) | (_, None) => ("Starting", Tone::Busy),
        (Some(ServerAction::Stopping), _) => ("Stopping", Tone::Busy),
        (Some(ServerAction::ChangingPort), _) if running => ("Restarting", Tone::Busy),
        _ if running => ("Running", Tone::Good),
        (_, Some(status)) if !status.supported => ("Unavailable", Tone::Off),
        _ => ("Not Running", Tone::Bad),
    }
}

/// How many of the servers for other programs run. Their tabs say more about each.
pub fn integrations_card(cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let running = |server: &Server| server.status(cx).is_some_and(|status| status.running);
    let active = Server::ALL.iter().filter(|server| running(server)).count();
    let tone = if active > 0 { Tone::Good } else { Tone::Bad };
    let label = SharedString::from(active_integrations(active));
    let state = text::xs(div(), theme)
        .id("active-integrations")
        .test_support()
        .aria_label(label.clone())
        .flex()
        .items_center()
        .gap(theme.space(1.5))
        .text_color(theme.colors.muted_foreground)
        .child(
            div()
                .size(theme.space(1.5))
                .rounded_full()
                .bg(tone.color(theme)),
        )
        .child(label);
    let lines = div().child("NeoDLP Integrations").child(state);
    layout(LucideIcon::Radio, lines, div(), cx)
}

fn active_integrations(count: usize) -> String {
    match count {
        0 => "No active integrations".into(),
        1 => "1 active integration".into(),
        _ => format!("{count} active integrations"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_active_integrations_are_counted() {
        assert_eq!(active_integrations(0), "No active integrations");
        assert_eq!(active_integrations(1), "1 active integration");
        assert_eq!(active_integrations(3), "3 active integrations");
    }

    #[test]
    fn the_server_state_is_told_in_a_word() {
        let status = |running, supported, error: Option<&str>| WsStatus {
            running,
            port: 53511,
            enabled: true,
            supported,
            error: error.map(Into::into),
        };
        let text = |status: Option<WsStatus>, action| server_state(status.as_ref(), action).0;
        let up = || Some(status(true, true, None));
        let down = || Some(status(false, true, None));
        assert_eq!(text(None, None), "Starting");
        assert_eq!(text(up(), None), "Running");
        assert_eq!(text(down(), None), "Not Running");
        assert_eq!(text(Some(status(false, false, None)), None), "Unavailable");
        assert_eq!(
            text(Some(status(false, true, Some("e"))), None),
            "Not Running"
        );
        let moving = Some(ServerAction::ChangingPort);
        assert_eq!(text(up(), moving), "Restarting");
        assert_eq!(text(down(), moving), "Not Running");
        assert_eq!(text(up(), Some(ServerAction::Starting)), "Starting");
        let renewing = Some(ServerAction::RenewingToken);
        assert_eq!(text(up(), renewing), "Running");
    }
}

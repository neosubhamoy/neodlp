//! The settings of the app and of its integrations with other programs.

mod access;
mod appearance;
mod cards;
mod commands;
mod cookies;
mod debug;
mod delay;
mod dependencies;
mod embedding;
mod field;
mod filesystem;
mod formats;
mod general;
mod info;
mod install;
mod network;
mod notifications;
mod pick;
mod port;
mod potoken;
mod rows;
mod sponsorblock;
pub mod state;
#[cfg(test)]
mod tests;

use super::{container_width, heading};
use crate::frame::footer::footer;
use crate::settings;
use crate::state::AppState;
use crate::ui::alert_dialog::alert_dialog_with;
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::dialog::DialogHandle;
use crate::ui::tabs::{Tab, Tabs};
use crate::ui::theme::{UiTheme, primitives::text};
use crate::widgets::question::question;
use crate::widgets::vertical_tabs::{VerticalTab, VerticalTabs};
use access::AccessTab;
use cards::YtDlpCard;
use commands::Commands;
use cookies::Cookies;
use delay::Delay;
use filesystem::Filesystem;
use general::General;
use gpui_icons::LucideIcon;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Div, Entity, Pixels, Subscription, TestSupportExt as _, Window, div,
    relative,
};
use info::Info;
use neodlp_core::integrations::Integration;
use network::Network;
use port::Port;
use potoken::Potoken;
use rows::panel;
use state::{AppTab, Server, show};

const INTEGRATIONS: &str = "integrations";

const APP_TABS: [VerticalTab<AppTab>; 14] = [
    tab(
        "tab-general",
        AppTab::General,
        "General",
        LucideIcon::Wrench,
    ),
    tab(
        "tab-appearance",
        AppTab::Appearance,
        "Appearance",
        LucideIcon::WandSparkles,
    ),
    tab(
        "tab-filesystem",
        AppTab::Filesystem,
        "Filesystem",
        LucideIcon::Folder,
    ),
    tab(
        "tab-formats",
        AppTab::Formats,
        "Formats",
        LucideIcon::FilePlay,
    ),
    tab(
        "tab-embedding",
        AppTab::Embedding,
        "Embedding",
        LucideIcon::FilePen,
    ),
    tab("tab-network", AppTab::Network, "Network", LucideIcon::Wifi),
    tab(
        "tab-cookies",
        AppTab::Cookies,
        "Cookies",
        LucideIcon::Cookie,
    ),
    tab(
        "tab-sponsorblock",
        AppTab::Sponsorblock,
        "Sponsorblock",
        LucideIcon::ShieldMinus,
    ),
    tab("tab-delay", AppTab::Delay, "Delay", LucideIcon::Timer),
    tab(
        "tab-potoken",
        AppTab::Potoken,
        "Potoken",
        LucideIcon::KeyRound,
    ),
    tab(
        "tab-notifications",
        AppTab::Notifications,
        "Notifications",
        LucideIcon::BellRing,
    ),
    tab(
        "tab-commands",
        AppTab::Commands,
        "Commands",
        LucideIcon::SquareTerminal,
    ),
    tab("tab-debug", AppTab::Debug, "Debug", LucideIcon::Bug),
    tab("tab-info", AppTab::Info, "Info", LucideIcon::Info),
];

const INTEGRATION_TABS: [VerticalTab<Server>; 3] = [
    tab(
        "tab-extension",
        Server::Extension,
        "Extension",
        LucideIcon::Puzzle,
    ),
    tab("tab-api", Server::Api, "API", LucideIcon::Braces),
    tab("tab-mcp", Server::Mcp, "MCP", LucideIcon::Bot),
];

const fn tab<T: Copy>(
    id: &'static str,
    value: T,
    title: &'static str,
    icon: LucideIcon,
) -> VerticalTab<T> {
    VerticalTab {
        id,
        value,
        title,
        icon,
    }
}

pub struct SettingsPage {
    ytdlp: Entity<YtDlpCard>,
    general: Entity<General>,
    filesystem: Entity<Filesystem>,
    network: Entity<Network>,
    cookies: Entity<Cookies>,
    delay: Entity<Delay>,
    potoken: Entity<Potoken>,
    commands: Entity<Commands>,
    info: Entity<Info>,
    extension_port: Entity<Port>,
    api: Entity<AccessTab>,
    mcp: Entity<AccessTab>,
    reset_dialog: DialogHandle,
    _subscriptions: Vec<Subscription>,
}

impl SettingsPage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            ytdlp: cx.new(|cx| YtDlpCard::new(window, cx)),
            general: cx.new(|cx| General::new(window, cx)),
            filesystem: cx.new(|cx| Filesystem::new(window, cx)),
            network: cx.new(|cx| Network::new(window, cx)),
            cookies: cx.new(|cx| Cookies::new(window, cx)),
            delay: cx.new(|cx| Delay::new(window, cx)),
            potoken: cx.new(|cx| Potoken::new(window, cx)),
            commands: cx.new(|cx| Commands::new(window, cx)),
            info: cx.new(|_| Info::new()),
            extension_port: cx.new(|cx| Port::new(Server::Extension, window, cx)),
            api: cx.new(|cx| AccessTab::new(Integration::Api, window, cx)),
            mcp: cx.new(|cx| AccessTab::new(Integration::Mcp, window, cx)),
            reset_dialog: DialogHandle::new(false),
            _subscriptions: rows::watch(cx),
        }
    }

    fn app_tab(&self, tab: AppTab, cx: &App) -> AnyElement {
        match tab {
            AppTab::General => self.general.clone().into_any_element(),
            AppTab::Appearance => appearance::appearance(cx).into_any_element(),
            AppTab::Filesystem => self.filesystem.clone().into_any_element(),
            AppTab::Formats => formats::formats(cx).into_any_element(),
            AppTab::Embedding => embedding::embedding(cx).into_any_element(),
            AppTab::Network => self.network.clone().into_any_element(),
            AppTab::Cookies => self.cookies.clone().into_any_element(),
            AppTab::Sponsorblock => sponsorblock::sponsorblock(cx).into_any_element(),
            AppTab::Delay => self.delay.clone().into_any_element(),
            AppTab::Potoken => self.potoken.clone().into_any_element(),
            AppTab::Notifications => notifications::notifications(cx).into_any_element(),
            AppTab::Commands => self.commands.clone().into_any_element(),
            AppTab::Debug => debug::debug(cx).into_any_element(),
            AppTab::Info => self.info.clone().into_any_element(),
        }
    }

    /// The card, and under it the tabs with the chosen one next to them.
    fn content(&self, cx: &App) -> Div {
        let theme = UiTheme::read(cx);
        let view = AppState::get(cx).settings_view;
        let view = view.read(cx);
        let (card, tabs, shown) = if view.integrations {
            let tabs = VerticalTabs::new(
                "integration-tabs",
                "Integrations",
                INTEGRATION_TABS,
                view.integration_tab,
                |tab, _, cx| show(|view| view.integration_tab = tab, cx),
            );
            let tab = match view.integration_tab {
                Server::Extension => panel(
                    [
                        access::extension_server(cx),
                        install::install(cx),
                        div().child(self.extension_port.clone()),
                    ],
                    cx,
                )
                .into_any_element(),
                Server::Api => self.api.clone().into_any_element(),
                Server::Mcp => self.mcp.clone().into_any_element(),
            };
            let shown = beside_tabs(tab, 0.9, theme.space(50.), theme);
            let card = cards::integrations_card(cx).into_any_element();
            (card, tabs.into_any_element(), shown)
        } else {
            let tabs = VerticalTabs::new(
                "app-tabs",
                "Application Settings",
                APP_TABS,
                view.app_tab,
                |tab, _, cx| show(|view| view.app_tab = tab, cx),
            );
            let share = if view.app_tab == AppTab::Info {
                0.8
            } else {
                0.7
            };
            let tab = self.app_tab(view.app_tab, cx);
            let shown = beside_tabs(tab, share, theme.space(130.), theme);
            let card = self.ytdlp.clone().into_any_element();
            (card, tabs.into_any_element(), shown)
        };
        div()
            .flex()
            .flex_col()
            .gap(theme.space(7.))
            .child(card)
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(theme.space(4.))
                    .child(tabs)
                    .child(shown),
            )
    }

    fn top_tabs(&self, cx: &App) -> Tabs {
        let integrations = AppState::get(cx).settings_view.read(cx).integrations;
        Tabs::new("settings-tabs")
            .aria_label("Settings")
            .selected(if integrations { INTEGRATIONS } else { "app" })
            .item(Tab::new("tab-app", "app", "Application"))
            .item(Tab::new("tab-integrations", INTEGRATIONS, "Integrations"))
            .on_change(|value, _, cx| {
                let integrations = *value == INTEGRATIONS;
                show(|view| view.integrations = integrations, cx)
            })
    }

    fn reset_button(&self, cx: &App) -> Button {
        let dialog = self.reset_dialog.clone();
        Button::new("reset")
            .variant(ButtonVariant::Destructive)
            .size(ButtonSize::Sm)
            .icon(LucideIcon::RotateCcw)
            .label("Reset")
            .disabled(AppState::get(cx).settings.read(cx).uses_defaults)
            .on_click(move |_, window, cx| dialog.open(window, cx))
    }

    fn reset_dialog(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        alert_dialog_with(
            "reset-dialog",
            &self.reset_dialog,
            |_, cx| {
                question(
                    "reset",
                    "Reset settings to default?",
                    "Are you sure you want to reset all settings to their default values? This \
                     action cannot be undone!",
                    "Reset",
                    None,
                    None,
                    cx,
                )
            },
            window,
            cx,
        )
        .on_ok(|_, _, cx| {
            settings::reset(cx);
            true
        })
    }
}

fn beside_tabs(tab: AnyElement, share: f32, min_height: Pixels, theme: &UiTheme) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .min_h(min_height)
        .pl(theme.space(4.))
        .border_l_1()
        .border_color(theme.colors.border)
        .child(text::sm(div(), theme).max_w(relative(share)).child(tab))
}

impl Render for SettingsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let page = div()
            .mx_auto()
            .w_full()
            .max_w(container_width(window))
            .min_h(window.viewport_size().height)
            .p(theme.space(4.))
            .flex()
            .flex_col()
            .gap(theme.space(6.))
            .child(heading(
                "Settings",
                "Manage your preferences and app settings",
                cx,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(self.top_tabs(cx))
                    .child(self.reset_button(cx)),
            )
            .child(self.content(cx));
        div()
            .id("settings-page")
            .test_support()
            .size_full()
            .overflow_y_scroll()
            .child(page)
            .child(footer(cx))
            .child(self.reset_dialog(window, cx))
    }
}

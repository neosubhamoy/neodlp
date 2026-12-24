//! The navigation on the left, which collapses to a strip of icons.

use super::REPOSITORY;
use crate::state::{AppState, Page};
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::card::{card, card_description, card_title};
use crate::ui::theme::{UiTheme, primitives::focus, primitives::text, transition_value};
use crate::ui::tooltip::{AnchoredTooltip as _, text_tooltip};
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::base::{Button as BaseButton, Placement};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Div, FontWeight, Pixels, SharedString, TestSupportExt as _, Window, div,
    linear_color_stop, linear_gradient, px, relative, rgb, svg,
};
use neodlp_core::settings::ColorScheme;

const OPEN: Pixels = px(256.);
const COLLAPSED: Pixels = px(48.);

#[derive(IntoElement)]
pub struct Sidebar {
    always_open: bool,
}

impl Sidebar {
    pub fn new() -> Self {
        Self { always_open: false }
    }

    /// For showing it over the page.
    pub fn always_open(mut self) -> Self {
        self.always_open = true;
        self
    }
}

impl Default for Sidebar {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for Sidebar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let app = AppState::get(cx);
        let open = self.always_open || app.sidebar.read(cx).open;
        let target = if open { 1. } else { 0. };
        let shown = transition_value("sidebar-width", target, theme.motion.normal, window, cx);
        // Things that don't fit in the strip wait until there is room.
        let settled = open && shown == 1.;
        let item = |page: Page| NavItem {
            page,
            open,
            badge: (page == Page::Library && settled)
                .then(|| app.downloads.read(cx).ongoing())
                .filter(|ongoing| *ongoing > 0),
        };
        let update = app.tools.read(cx).app_update.clone();
        let (downloader, library, settings) = (
            item(Page::Downloader),
            item(Page::Library),
            item(Page::Settings),
        );
        div()
            .id("sidebar")
            .test_support()
            .flex()
            .flex_col()
            .flex_none()
            .h_full()
            .w(COLLAPSED + (OPEN - COLLAPSED) * shown)
            .overflow_hidden()
            .bg(theme.colors.sidebar)
            .text_color(theme.colors.sidebar_foreground)
            .border_r_1()
            .border_color(theme.colors.sidebar_border)
            .child(header(shown, &app, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .gap(theme.space(1.))
                    .p(theme.space(2.))
                    .child(downloader)
                    .child(library),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme.space(2.))
                    .p(theme.space(2.))
                    .when_some(update, |footer, version| {
                        if settled {
                            footer.child(update_card(&version, cx))
                        } else if !open {
                            footer.child(update_hint(cx))
                        } else {
                            footer
                        }
                    })
                    .child(settings),
            )
    }
}

fn header(shown: f32, app: &AppState, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    div()
        .flex()
        .items_center()
        .gap(theme.space(2.))
        .p(theme.space(2.) + theme.space(2.) * shown)
        .child(logo(app.settings.read(cx).values.color_scheme, cx))
        .child(
            div()
                .flex_none()
                .whitespace_nowrap()
                .line_height(relative(1.25))
                .child(
                    div()
                        .text_size(theme.text(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Neo Downloader Plus"),
                )
                .child(
                    div()
                        .text_size(theme.text(12.))
                        .child(format!("v{}", app.environment.version)),
                ),
        )
}

/// In the app's own colours, or those of the chosen scheme.
fn logo(scheme: ColorScheme, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let (from, to) = if scheme == ColorScheme::Default {
        (rgb(0x4444FF), rgb(0xFF43D0))
    } else {
        (theme.colors.chart_5, theme.colors.chart_1)
    };
    div()
        .flex_none()
        .size(theme.space(8.))
        .rounded(theme.radius.md)
        .border_1()
        .border_color(theme.colors.border)
        .bg(linear_gradient(
            135.,
            linear_color_stop(from, 0.13),
            linear_color_stop(to, 0.87),
        ))
        .child(
            svg()
                .path("icons/logo-arrow.svg")
                .size_full()
                .text_color(rgb(0xFAFAFA)),
        )
}

#[derive(IntoElement)]
struct NavItem {
    page: Page,
    open: bool,
    badge: Option<usize>,
}

impl RenderOnce for NavItem {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let colors = theme.colors;
        let current = AppState::get(cx).page;
        let (page, title) = (self.page, self.page.title());
        let active = *current.read(cx) == page;
        let ring = theme.clone();
        let item = text::sm(BaseButton::new(page.id()), &theme)
            .accessibility_label(title)
            .relative()
            .flex()
            .items_center()
            .justify_start()
            .gap(theme.space(2.))
            .h(theme.space(8.))
            .p(theme.space(2.))
            .overflow_hidden()
            .whitespace_nowrap()
            .rounded(theme.radius.md)
            .when(active, |item| {
                item.bg(colors.sidebar_accent)
                    .text_color(colors.sidebar_accent_foreground)
                    .font_weight(FontWeight::MEDIUM)
            })
            .hover(move |style| {
                style
                    .bg(colors.sidebar_accent)
                    .text_color(colors.sidebar_accent_foreground)
            })
            .focus_visible(move |style| focus::ring(style, &ring))
            .on_click(move |_, _, cx| {
                current.update(cx, |current, cx| {
                    *current = page;
                    cx.notify();
                })
            })
            .child(
                lucide(page.icon())
                    .flex_none()
                    .size(theme.space(4.))
                    .text_color(colors.primary),
            )
            .child(title)
            .when_some(self.badge, |item, ongoing| {
                item.child(
                    div()
                        .id("ongoing-downloads")
                        .test_support()
                        .aria_label(SharedString::from(format!("{ongoing} ongoing downloads")))
                        .absolute()
                        .right(theme.space(2.))
                        .h(theme.space(5.))
                        .min_w(theme.space(5.))
                        .px(theme.space(1.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(colors.primary)
                        .text_color(colors.primary_foreground)
                        .text_size(theme.text(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(ongoing.to_string()),
                )
            });
        div()
            .relative()
            .min_w(theme.space(8.))
            .child(item)
            .when(!self.open, |row| {
                row.anchored_tooltip_at(Placement::Right, move |_, cx| {
                    text_tooltip(title.into(), cx)
                })
            })
    }
}

fn update_hint(cx: &App) -> impl IntoElement {
    let theme = UiTheme::read(cx);
    div()
        .id("update-hint")
        .test_support()
        .relative()
        .size(theme.space(8.))
        .flex()
        .items_center()
        .justify_center()
        .child(
            lucide(LucideIcon::CircleArrowUp)
                .size(theme.space(4.))
                .text_color(theme.colors.primary),
        )
        .anchored_tooltip_at(Placement::Right, |_, cx| {
            let text = "Update Available\n(Expand sidebar to view update)";
            text_tooltip(text.into(), cx)
        })
}

/// Installing from inside the app comes with the updater; until then the download page has to do.
fn update_card(version: &str, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let release = format!("{REPOSITORY}/releases/tag/v{version}");
    let changelog = release.clone();
    card(cx)
        .gap(theme.space(4.))
        .p(theme.space(4.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(theme.space(1.))
                .child(
                    card_title(cx)
                        .text_size(theme.text(14.))
                        .line_height(theme.text(20.))
                        .child(format!("Update Available (v{version})")),
                )
                .child(card_description(cx).child(
                    "A newer version of NeoDLP is available. Please update to the latest \
                     version for the best experience.",
                ))
                .child(
                    div()
                        .id("read-changelog")
                        .test_support()
                        .mt(theme.space(1.))
                        .text_size(theme.text(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .cursor_pointer()
                        .on_click(move |_, _, cx| cx.open_url(&changelog))
                        .child("✨ Read Changelog"),
                ),
        )
        .child(
            Button::new("download-update")
                .variant(ButtonVariant::Default)
                .size(ButtonSize::Sm)
                .w_full()
                .label("Download Now")
                .on_click(move |_, _, cx| cx.open_url(&release)),
        )
}

#[cfg(test)]
mod tests {
    use crate::state::Page;
    use crate::testing::{download, open_window, settle};
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{TestAppContext, px, size};

    #[gpui_kit::test]
    fn the_items_switch_pages(cx: &mut TestAppContext) {
        let (_, app, cx) = open_window(cx);
        for (id, page) in [
            ("nav-library", Page::Library),
            ("nav-settings", Page::Settings),
            ("nav-downloader", Page::Downloader),
        ] {
            cx.update(|window, cx| window.click(id, cx));
            cx.update(|_, cx| assert_eq!(*app.page.read(cx), page));
        }
    }

    #[gpui_kit::test]
    fn it_collapses_to_icons_and_stays_so_on_the_next_window(cx: &mut TestAppContext) {
        let (_, app, cx) = open_window(cx);
        let width = |cx: &mut gpui_kit::VisualTestContext| {
            settle(cx);
            cx.update(|window, _| window.find("sidebar").bounds().size.width)
        };
        assert_eq!(width(cx), px(256.));
        cx.update(|window, cx| window.click("toggle-sidebar", cx));
        assert_eq!(width(cx), px(48.));
        cx.update(|_, cx| assert!(!app.sidebar.read(cx).open, "outlives the window"));
        cx.simulate_keystrokes("secondary-b");
        assert_eq!(width(cx), px(256.));
    }

    #[gpui_kit::test]
    fn the_badge_counts_what_is_ongoing_while_there_is_room(cx: &mut TestAppContext) {
        let (_, app, cx) = open_window(cx);
        cx.update(|window, _| assert!(window.try_find("ongoing-downloads").is_none()));
        cx.update(|_, cx| {
            app.downloads.update(cx, |downloads, cx| {
                downloads.set_loaded(
                    [
                        "starting",
                        "downloading",
                        "queued",
                        "paused",
                        "completed",
                        "errored",
                    ]
                    .map(|status| download(status, status))
                    .into(),
                );
                cx.notify();
            });
        });
        settle(cx);
        cx.update(|window, _| {
            window.find_by_label("3 ongoing downloads");
        });
        cx.update(|window, cx| window.click("toggle-sidebar", cx));
        settle(cx);
        cx.update(|window, _| assert!(window.try_find("ongoing-downloads").is_none()));
    }

    #[gpui_kit::test]
    fn a_new_version_is_offered(cx: &mut TestAppContext) {
        let (_, app, cx) = open_window(cx);
        cx.update(|window, cx| {
            assert!(window.try_find("download-update").is_none());
            app.tools.update(cx, |tools, cx| {
                tools.app_update = Some("9.0.0".into());
                cx.notify();
            });
        });
        settle(cx);
        cx.update(|window, cx| window.click("download-update", cx));
        assert_eq!(
            cx.opened_url().as_deref(),
            Some("https://github.com/neosubhamoy/neodlp/releases/tag/v9.0.0")
        );
        cx.update(|window, cx| window.click("toggle-sidebar", cx));
        settle(cx);
        cx.update(|window, _| {
            window.find("update-hint");
            assert!(window.try_find("download-update").is_none());
        });
    }

    #[gpui_kit::test]
    fn a_narrow_window_shows_it_over_the_page_on_request(cx: &mut TestAppContext) {
        let (_, app, cx) = open_window(cx);
        cx.simulate_resize(size(px(600.), px(600.)));
        settle(cx);
        cx.update(|window, _| assert!(window.try_find("sidebar").is_none()));
        cx.update(|window, cx| window.click("toggle-sidebar", cx));
        settle(cx);
        cx.update(|window, cx| window.click("nav-library", cx));
        settle(cx);
        cx.update(|window, cx| {
            assert_eq!(*app.page.read(cx), Page::Library);
            assert!(window.try_find("sidebar").is_none(), "out of the way again");
            assert!(app.sidebar.read(cx).open, "wide windows are not affected");
        });
    }
}

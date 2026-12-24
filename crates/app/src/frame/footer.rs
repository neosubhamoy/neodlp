//! The credits at the end of the settings page.

use super::{HOMEPAGE, REPOSITORY};
use crate::state::AppState;
use crate::ui::theme::UiTheme;
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, SharedString, Svg, TestSupportExt as _, div, img, svg};

pub fn footer(cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let version = AppState::get(cx).environment.version;
    let year = jiff::ZonedDateTime::now().year();
    let small = theme.space(3.);
    let muted = theme.colors.muted_foreground;
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .p(theme.space(4.))
        .border_t_1()
        .border_color(theme.colors.border)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(theme.space(1.))
                .child(
                    div()
                        .flex()
                        .text_size(theme.text(14.))
                        .line_height(theme.text(20.))
                        .child(format!("NeoDLP v{version} © 2025 - {year}  |  "))
                        .child(
                            div()
                                .id("license")
                                .test_support()
                                .cursor_pointer()
                                .on_click(|_, _, cx| {
                                    cx.open_url(&format!("{REPOSITORY}/blob/main/LICENSE"))
                                })
                                .child("MIT License"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(theme.space(1.))
                        .text_size(theme.text(12.))
                        .line_height(theme.text(16.))
                        .text_color(muted)
                        .child("Proudly Made with")
                        .child(
                            lucide(LucideIcon::Heart)
                                .size(small)
                                .text_color(theme.colors.primary),
                        )
                        .child("in India")
                        .child(img("icons/flag-india.svg").w(theme.space(4.))),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(theme.space(2.))
                .child(link(
                    "homepage",
                    "Homepage",
                    HOMEPAGE,
                    lucide(LucideIcon::Globe),
                    cx,
                ))
                .child(link(
                    "github",
                    "GitHub",
                    REPOSITORY,
                    svg().path("icons/github.svg"),
                    cx,
                )),
        )
}

fn link(
    id: &'static str,
    label: &'static str,
    url: &'static str,
    icon: Svg,
    cx: &App,
) -> impl IntoElement {
    let theme = UiTheme::read(cx);
    let hover = theme.colors.foreground;
    div()
        .id(id)
        .test_support()
        .aria_label(SharedString::from(label))
        .group(label)
        .cursor_pointer()
        .on_click(move |_, _, cx| cx.open_url(url))
        .child(
            icon.size(theme.space(4.))
                .text_color(theme.colors.muted_foreground)
                .group_hover(label, move |style| style.text_color(hover)),
        )
}

#[cfg(test)]
mod tests {
    use crate::state::Page;
    use crate::testing::{open_window, settle};
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{ScrollDelta, TestAppContext, point, px};

    #[gpui_kit::test]
    fn it_belongs_to_the_settings_and_links_to_the_project(cx: &mut TestAppContext) {
        let (_, app, cx) = open_window(cx);
        cx.update(|window, _| assert!(window.try_find("license").is_none()));
        cx.update(|_, cx| {
            app.page.update(cx, |page, cx| {
                *page = Page::Settings;
                cx.notify();
            })
        });
        settle(cx);
        for (id, url) in [
            (
                "license",
                "https://github.com/neosubhamoy/neodlp/blob/main/LICENSE",
            ),
            ("homepage", "https://neodlp.neosubhamoy.com"),
            ("github", "https://github.com/neosubhamoy/neodlp"),
        ] {
            cx.update(|window, cx| {
                let down = ScrollDelta::Pixels(point(px(0.), px(-5000.)));
                window.scroll("settings-page", down, cx);
                window.render_frame(cx);
                window.click(id, cx);
            });
            assert_eq!(cx.opened_url().as_deref(), Some(url));
        }
    }
}

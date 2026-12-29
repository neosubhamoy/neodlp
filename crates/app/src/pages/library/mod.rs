//! The pages with everything that is being downloaded and that was.

pub mod card;
pub mod completed;
pub mod queue;
pub mod row;
pub mod state;

use super::container_width;
use crate::state::{AppState, Page as AppPage};
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::theme::UiTheme;
use crate::widgets::empty::empty;
use gpui_icons::LucideIcon;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Div, SharedString, Stateful, TestSupportExt as _, Window, div, px,
};

/// A page that scrolls, with `parts` below each other. `nothing` is shown in its middle.
fn page(
    id: &'static str,
    parts: impl IntoIterator<Item = Div>,
    nothing: Option<AnyElement>,
    window: &Window,
    cx: &App,
) -> Stateful<Div> {
    let theme = UiTheme::read(cx);
    let column = || div().flex().flex_col();
    let parts = column().gap(theme.space(4.)).children(parts);
    let content = column()
        .mx_auto()
        .w_full()
        .max_w(container_width(window))
        .p(theme.space(4.));
    let content = match nothing {
        None => content.child(parts),
        // What is above and below shares the rest of the height equally.
        Some(nothing) => content
            .min_h_full()
            .child(parts.flex_1().flex_basis(px(0.)))
            .child(nothing)
            .child(div().flex_1().flex_basis(px(0.))),
    };
    div().id(id).size_full().overflow_y_scroll().child(content)
}

/// The way to the page that fills an empty list.
fn new_download(cx: &App) -> Button {
    let theme = UiTheme::read(cx);
    let page = AppState::get(cx).page;
    Button::new("new-download")
        .variant(ButtonVariant::Link)
        .size(ButtonSize::Sm)
        .text_color(theme.colors.muted_foreground)
        .label("Spin Up a New Download")
        .icon_end(LucideIcon::ArrowUpRight)
        .on_click(move |_, _, cx| {
            page.update(cx, |page, cx| {
                *page = AppPage::Downloader;
                cx.notify();
            })
        })
}

/// An empty list, with something to do about it.
fn nothing(
    icon: LucideIcon,
    title: &'static str,
    text: impl Into<SharedString>,
    action: Button,
    cx: &App,
) -> AnyElement {
    let theme = UiTheme::read(cx);
    empty(icon, title, text, cx)
        .flex_none()
        .py(theme.space(4.))
        .child(action)
        .id("nothing")
        .test_support()
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use crate::testing::{download, open_completed, open_queue};
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{TestAppContext, VisualTestContext, px, size};

    fn assert_centered(cx: &mut VisualTestContext) {
        cx.update(|window, _| {
            let page = window.find("page").bounds();
            let distance = window.find("nothing").bounds().center() - page.center();
            assert!(distance.x.abs() <= px(1.), "{distance:?}");
            assert!(distance.y.abs() <= px(1.), "{distance:?}");
        });
    }

    #[gpui_kit::test]
    fn an_empty_queue_says_so_in_the_middle(cx: &mut TestAppContext) {
        let (_, _, cx) = open_queue(Vec::new(), cx);
        assert_centered(cx);
    }

    #[gpui_kit::test]
    fn an_empty_list_says_so_in_the_middle(cx: &mut TestAppContext) {
        let (_, _, cx) = open_completed(Vec::new(), cx);
        assert_centered(cx);
    }

    #[gpui_kit::test]
    fn a_low_window_keeps_it_below_the_tabs(cx: &mut TestAppContext) {
        let (_, _, cx) = open_completed(Vec::new(), cx);
        cx.simulate_resize(size(px(900.), px(300.)));
        cx.run_until_parked();
        cx.update(|window, _| {
            let tabs = window.find("filter-all").bounds();
            assert!(window.find("nothing").bounds().top() >= tabs.bottom());
        });
    }

    #[gpui_kit::test]
    fn lines_of_the_list_are_apart(cx: &mut TestAppContext) {
        let downloads = ["a", "b"].map(|id| download(id, "completed"));
        let (_, _, cx) = open_completed(downloads.into(), cx);
        cx.update(|window, _| {
            let mut lines = ["a", "b"].map(|id| window.find(format!("download-{id}")).bounds());
            lines.sort_by_key(|line| line.top());
            assert_eq!(lines[1].top() - lines[0].bottom(), px(8.));
        });
    }
}

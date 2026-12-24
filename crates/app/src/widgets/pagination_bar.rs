//! The links to the pages of a long list.

use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::theme::UiTheme;
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, SharedString, Window, div};
use neodlp_core::logic::paginate::Page;
use std::rc::Rc;

/// The first, the last and the pages around the current one; `None` for what is left out.
fn links(page: &Page) -> Vec<Option<usize>> {
    let mut links = Vec::new();
    let mut previous = 0;
    for number in 1..=page.last {
        if number != 1 && number != page.last && number.abs_diff(page.current) > 1 {
            continue;
        }
        if number - previous > 1 {
            links.push(None);
        }
        links.push(Some(number));
        previous = number;
    }
    links
}

pub fn pagination_bar(
    page: &Page,
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let theme = UiTheme::read(cx);
    let on_select = Rc::new(on_select);
    let link = |id: SharedString, target: Option<usize>| {
        let on_select = on_select.clone();
        Button::new(id)
            .variant(ButtonVariant::Ghost)
            .disabled(target.is_none())
            .when_some(target, |link, target| {
                link.on_click(move |_, window, cx| on_select(target, window, cx))
            })
    };

    let numbers = links(page).into_iter().map(|number| match number {
        Some(number) => link(format!("page-{number}").into(), Some(number))
            .size(ButtonSize::Icon)
            .when(number == page.current, |link| {
                link.variant(ButtonVariant::Outline)
            })
            .label(number.to_string())
            .into_any_element(),
        None => div()
            .size(theme.space(9.))
            .flex()
            .items_center()
            .justify_center()
            .child(
                lucide(LucideIcon::Ellipsis)
                    .size(theme.space(4.))
                    .text_color(theme.colors.foreground),
            )
            .into_any_element(),
    });
    div()
        .w_full()
        .mt(theme.space(4.))
        .flex()
        .justify_center()
        .gap(theme.space(1.))
        .child(
            link("previous-page".into(), page.previous())
                .icon(LucideIcon::ChevronLeft)
                .label("Previous"),
        )
        .children(numbers)
        .child(
            link("next-page".into(), page.next())
                .label("Next")
                .icon_end(LucideIcon::ChevronRight),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Context, TestAppContext};

    fn text(pages: usize, current: usize) -> String {
        let link = |link: Option<usize>| link.map_or("…".into(), |number| number.to_string());
        let page = Page::new(pages, current, 1);
        links(&page)
            .into_iter()
            .map(link)
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn distant_pages_are_left_out() {
        assert_eq!(text(1, 1), "1");
        assert_eq!(text(4, 2), "1 2 3 4");
        assert_eq!(text(9, 1), "1 2 … 9");
        assert_eq!(text(9, 4), "1 … 3 4 5 … 9");
        assert_eq!(text(9, 5), "1 … 4 5 6 … 9");
        assert_eq!(text(9, 9), "1 … 8 9");
    }

    struct Host(usize);

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let host = cx.entity();
            let select = move |page, _: &mut Window, cx: &mut App| {
                host.update(cx, |host, cx| {
                    host.0 = page;
                    cx.notify();
                })
            };
            pagination_bar(&Page::new(9, self.0, 1), select, cx)
        }
    }

    #[gpui_kit::test]
    fn links_open_their_page(cx: &mut TestAppContext) {
        cx.update(crate::theme::init);
        let (host, cx) = cx.add_window_view(|_, _| Host(1));
        for (id, expected) in [
            ("previous-page", 1),
            ("next-page", 2),
            ("page-9", 9),
            ("next-page", 9),
            ("page-8", 8),
            ("previous-page", 7),
        ] {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.click(id, cx);
            });
            assert_eq!(host.read_with(cx, |host, _| host.0), expected, "{id}");
        }
    }
}

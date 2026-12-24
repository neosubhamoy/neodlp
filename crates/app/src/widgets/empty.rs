//! What a list shows when there is nothing in it.

use crate::ui::theme::{UiTheme, primitives::text};
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, FontWeight, SharedString, div};

/// Centered; what can be done about it goes in as a child.
pub fn empty(
    icon: LucideIcon,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    cx: &App,
) -> Div {
    let theme = UiTheme::read(cx);
    div()
        .w_full()
        .p(theme.space(12.))
        .flex()
        .flex_col()
        .items_center()
        .gap(theme.space(4.))
        .text_center()
        .child(
            div()
                .size(theme.space(10.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme.radius.lg)
                .bg(theme.colors.muted)
                .child(
                    lucide(icon)
                        .size(theme.space(6.))
                        .text_color(theme.colors.primary),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(theme.space(2.))
                .child(
                    div()
                        .text_size(theme.text(18.))
                        .line_height(theme.text(28.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(title.into()),
                )
                .child(
                    text::sm(div(), theme)
                        .line_height(theme.text(22.75))
                        // Breaks the text into lines of similar length.
                        .max_w(theme.space(82.))
                        .text_color(theme.colors.muted_foreground)
                        .child(description.into()),
                ),
        )
}

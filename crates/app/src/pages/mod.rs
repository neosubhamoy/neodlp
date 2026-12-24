//! The pages shown next to the sidebar.

pub mod downloader;
pub mod library;
pub mod settings;

use crate::ui::theme::{UiTheme, primitives::text};
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, FontWeight, Pixels, Window, div, px};

/// Where Tailwind's `xl` begins.
pub const WIDE: Pixels = px(1280.);

/// Like Tailwind's `container`: no wider than the last breakpoint that the window reaches.
pub fn container_width(window: &Window) -> Pixels {
    let window = window.viewport_size().width;
    let breakpoints = [640., 768., 1024., 1280., 1536.].map(px);
    let reached = breakpoints.into_iter().rev().find(|width| *width <= window);
    reached.unwrap_or(window)
}

/// The title at the top of a page.
pub fn heading(title: &'static str, description: &'static str, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    div()
        .flex()
        .flex_col()
        .gap(theme.space(0.5))
        .child(
            div()
                .text_size(theme.text(20.))
                .line_height(theme.text(28.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(
            text::sm(div(), theme)
                .text_color(theme.colors.muted_foreground)
                .child(description),
        )
}

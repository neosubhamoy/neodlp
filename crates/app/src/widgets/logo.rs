//! The app's logo and icons on the same gradient.

use crate::state::AppState;
use crate::ui::theme::UiTheme;
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, Pixels, Rgba, div, linear_color_stop, linear_gradient, rgb, svg};
use neodlp_core::settings::ColorScheme;

/// Blue and pink, or the matching colours of the chosen scheme.
fn colors(cx: &App) -> (Rgba, Rgba) {
    let scheme = AppState::get(cx).settings.read(cx).values.color_scheme;
    if scheme == ColorScheme::Default {
        (rgb(0x4444FF), rgb(0xFF43D0))
    } else {
        let colors = UiTheme::read(cx).colors;
        (colors.chart_5, colors.chart_1)
    }
}

pub fn logo(size: Pixels, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let (from, to) = colors(cx);
    div()
        .flex_none()
        .size(size)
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

/// A square with a white icon, for the cards at the top of the settings.
pub fn gradient_icon(icon: LucideIcon, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let (blue, pink) = colors(cx);
    div()
        .flex_none()
        .size(theme.space(10.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.radius.md)
        .border_1()
        .border_color(theme.colors.border)
        .bg(linear_gradient(
            65.,
            linear_color_stop(pink, 0.),
            linear_color_stop(blue, 1.),
        ))
        .child(lucide(icon).size(theme.space(5.)).text_color(rgb(0xFFFFFF)))
}

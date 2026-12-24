//! Cards, which gpuicn does not have. Put the parts inside [`card`] in the order they are listed.

use super::theme::{
    UiTheme,
    primitives::{control_shadow, text},
};
use gpui_kit::{App, Div, FontWeight, Styled as _, div};

pub fn card(cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    control_shadow(text::sm(div(), theme), theme)
        .flex()
        .flex_col()
        .gap(theme.space(6.))
        .py(theme.space(6.))
        .overflow_hidden()
        .rounded(theme.radius.xl)
        .border_1()
        .border_color(theme.colors.foreground.opacity(0.1))
        .bg(theme.colors.card)
        .text_color(theme.colors.card_foreground)
}

pub fn card_header(cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    div()
        .flex()
        .flex_col()
        .gap(theme.space(1.))
        .px(theme.space(6.))
}

pub fn card_title(cx: &App) -> Div {
    text::base(div(), UiTheme::read(cx)).font_weight(FontWeight::MEDIUM)
}

pub fn card_description(cx: &App) -> Div {
    text::muted(div(), UiTheme::read(cx))
}

pub fn card_content(cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    div()
        .flex()
        .flex_col()
        .gap(theme.space(3.))
        .px(theme.space(6.))
}

pub fn card_footer(cx: &App) -> Div {
    div().flex().items_center().px(UiTheme::read(cx).space(6.))
}

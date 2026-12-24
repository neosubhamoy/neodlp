//! The name next to a control. The control still needs its own accessible label.

use super::theme::UiTheme;
use gpui_kit::{App, Div, FontWeight, ParentElement as _, SharedString, Styled as _, div};

pub fn label(text: impl Into<SharedString>, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    div()
        .flex()
        .items_center()
        .gap(theme.space(2.))
        .text_size(theme.text(14.))
        .line_height(theme.text(14.))
        .font_weight(FontWeight::MEDIUM)
        .child(text.into())
}

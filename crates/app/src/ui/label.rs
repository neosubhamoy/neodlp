//! The name next to a control. The control still needs its own accessible label.

use super::theme::UiTheme;
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, FontWeight, SharedString, TestSupportExt as _, Window, div};
use std::rc::Rc;

/// What a switch or checkbox does with its new value.
pub type OnChange = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

/// The name of a switch or checkbox that is `on` or not. A click on it changes the control as well.
/// Its id is `<control>-label`.
pub fn label_for(
    control: &'static str,
    text: impl Into<SharedString>,
    on: bool,
    disabled: bool,
    on_change: OnChange,
    cx: &App,
) -> impl IntoElement {
    label(text, cx)
        .id(SharedString::from(format!("{control}-label")))
        .test_support()
        .when(!disabled, |label| {
            label.on_click(move |_, window, cx| on_change(&!on, window, cx))
        })
}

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

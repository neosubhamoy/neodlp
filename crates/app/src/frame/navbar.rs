//! The bar above the page: its title, the sidebar's button and the log viewer's.

use crate::state::Page;
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::dialog::DialogHandle;
use crate::ui::theme::UiTheme;
use crate::ui::tooltip::{AnchoredTooltip as _, text_tooltip};
use gpui_icons::LucideIcon;
use gpui_kit::base::Placement;
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, FontWeight, Window, div};

pub fn navbar(
    page: Page,
    logs: &DialogHandle,
    toggle_sidebar: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let theme = UiTheme::read(cx);
    let logs = logs.clone();
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .px(theme.space(4.))
        .py(theme.space(3.))
        .border_b_1()
        .border_color(theme.colors.border)
        .child(
            div()
                .flex()
                .items_start()
                .gap(theme.space(4.))
                .child(
                    Button::new("toggle-sidebar")
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::IconSm)
                        .aria_label("Toggle Sidebar")
                        .icon(LucideIcon::PanelLeft)
                        .on_click(move |_, window, cx| toggle_sidebar(window, cx)),
                )
                .child(
                    div()
                        .text_size(theme.text(18.))
                        .line_height(theme.text(28.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(page.title()),
                ),
        )
        .child(
            Button::new("open-logs")
                .variant(ButtonVariant::Outline)
                .size(ButtonSize::Icon)
                .aria_label("Logs")
                .icon(LucideIcon::Terminal)
                .on_click(move |_, window, cx| logs.open(window, cx))
                .anchored_tooltip_at(Placement::Bottom, |_, cx| text_tooltip("Logs".into(), cx)),
        )
}

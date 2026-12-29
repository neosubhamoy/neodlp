//! A small dialog that asks before something is lost.

use crate::ui::alert_dialog::{alert_dialog_action, alert_dialog_cancel};
use crate::ui::button::ButtonVariant;
use crate::ui::dialog::{dialog_description, dialog_popup, dialog_title};
use crate::ui::theme::{ThemeMode, UiTheme};
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, SharedString, Stateful, div};

/// Everything is centered. The buttons are `<id>-no` and `<id>-yes`. Goes into an
/// [`alert_dialog_with`](crate::ui::alert_dialog::alert_dialog_with), whose `on_ok` does the work.
pub fn question(
    id: &'static str,
    title: impl Into<SharedString>,
    text: &'static str,
    yes: &'static str,
    icon: Option<LucideIcon>,
    extra: Option<Div>,
    cx: &App,
) -> Stateful<Div> {
    let theme = UiTheme::read(cx);
    let title = title.into();
    let part = |name: &str| SharedString::from(format!("{id}-{name}"));
    dialog_popup(part("popup"), title.clone(), cx)
        .max_w(theme.space(80.))
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(theme.space(1.5))
                .text_center()
                .children(icon.map(|icon| large_icon(icon, theme)))
                .child(
                    dialog_title(part("title"), cx)
                        .text_size(theme.text(18.))
                        .line_height(theme.text(28.))
                        .child(title),
                )
                .child(dialog_description(part("description"), cx).child(text))
                .children(extra),
        )
        .child(
            div()
                .flex()
                .gap(theme.space(2.))
                .child(alert_dialog_cancel(part("no")).flex_1().child("Cancel"))
                .child(
                    alert_dialog_action(part("yes"))
                        .variant(ButtonVariant::Destructive)
                        .flex_1()
                        .child(yes),
                ),
        )
}

fn large_icon(icon: LucideIcon, theme: &UiTheme) -> Div {
    let red = theme.colors.destructive;
    let tint = if theme.mode == ThemeMode::Dark {
        0.2
    } else {
        0.1
    };
    div()
        .size(theme.space(16.))
        .mb(theme.space(2.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.radius.md)
        .bg(red.opacity(tint))
        .child(lucide(icon).size(theme.space(8.)).text_color(red))
}

//! Longer explanations in a frame, and the labels of radio buttons.

use crate::ui::alert::Alert;
use crate::ui::radio_group::RadioItem;
use crate::ui::theme::{UiTheme, primitives::text};
use gpui_icons::LucideIcon;
use gpui_kit::prelude::*;
use gpui_kit::{App, FontWeight, SharedString, div};

pub fn notice(
    id: &'static str,
    icon: LucideIcon,
    title: &'static str,
    description: &'static str,
    cx: &App,
) -> Alert {
    let theme = UiTheme::read(cx);
    Alert::new(id).icon(icon).title(title).child(
        text::xs(div(), theme)
            .w_full()
            // The alert leaves more room than a title and its text need.
            .mt(-theme.space(1.5))
            .text_color(theme.colors.muted_foreground)
            .child(description),
    )
}

pub fn radio(id: String, value: &str, name: impl Into<SharedString>, cx: &App) -> RadioItem {
    RadioItem::new(SharedString::from(id), value.to_owned())
        .label(name)
        .gap(UiTheme::read(cx).space(3.))
        .font_weight(FontWeight::MEDIUM)
}

//! A finished download as a line of a list.

use super::card::{kind_icon, part};
use crate::images::ImageSize;
use crate::ui::theme::{UiTheme, primitives::text};
use crate::widgets::thumbnail::Thumbnail;
use gpui_icons::lucide;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Div, TestSupportExt as _, div};
use neodlp_core::downloader::repo::DownloadState;
use neodlp_core::logic::library;

/// `select`, a small picture, the title over what is known about the file, and `buttons`.
pub fn row(download: &DownloadState, select: AnyElement, buttons: Div, cx: &App) -> AnyElement {
    let theme = UiTheme::read(cx);
    let muted = theme.colors.muted_foreground;
    let picture = Thumbnail::new(
        part("thumbnail", download),
        download.thumbnail.clone(),
        ImageSize::Small,
    );
    div()
        .id(part("download", download))
        .test_support()
        .w_full()
        .px(theme.space(3.))
        .py(theme.space(2.))
        .rounded(theme.radius.lg)
        .border_1()
        .border_color(theme.colors.border)
        .flex()
        .items_center()
        .gap(theme.space(3.))
        .child(select)
        .child(div().flex_none().w(theme.space(16.)).child(picture.cover()))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    text::sm(div(), theme)
                        .truncate()
                        .child(library::title(download).to_owned()),
                )
                .child(
                    text::xs(div(), theme)
                        .flex()
                        .items_center()
                        .gap(theme.space(1.5))
                        .text_color(muted)
                        .child(
                            lucide(kind_icon(download))
                                .flex_none()
                                .size(theme.space(3.5))
                                .text_color(theme.colors.primary),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .child(library::facts(download).join(" • ")),
                        ),
                ),
        )
        .child(
            buttons
                .flex_none()
                .flex()
                .items_center()
                .gap(theme.space(1.5)),
        )
        .into_any_element()
}

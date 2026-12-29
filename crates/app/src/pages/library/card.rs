//! A download as a card, finished or not.

use crate::images::{ImageSize, Picture};
use crate::state::AppState;
use crate::ui::spinner::Spinner;
use crate::ui::theme::{UiTheme, primitives::text};
use crate::widgets::thumbnail::Thumbnail;
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::TestSupportExt as _;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Div, ObjectFit, SharedString, div, img, px, relative};
use neodlp_core::downloader::repo::DownloadState;
use neodlp_core::images::StackLayer;
use neodlp_core::logic::library::{self, Kind};

/// Names an element of one download.
pub fn part(name: &str, download: &DownloadState) -> SharedString {
    format!("{name}-{}", download.record.download_id).into()
}

/// The picture and the file's type on the left, `details` over `buttons` on the right. `select`
/// comes before all that.
pub fn card(
    download: &DownloadState,
    select: Option<AnyElement>,
    details: Div,
    buttons: Div,
    cx: &mut App,
) -> AnyElement {
    let picture = picture(download, cx);
    let theme = UiTheme::read(cx);
    let selectable = select.is_some();
    let column = || {
        div()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_between()
            .gap(theme.space(2.))
    };
    div()
        .id(part("download", download))
        .test_support()
        .w_full()
        .p(theme.space(4.))
        .flex()
        .gap(theme.space(4.))
        .rounded(theme.radius.lg)
        .border_1()
        .border_color(theme.colors.border)
        .children(select)
        .child(
            column()
                .w(relative(0.3))
                .when(selectable, |column| {
                    column.flex_none().w(relative(0.25)).min_w(theme.space(36.))
                })
                .child(picture)
                .child(file_label(download, cx)),
        )
        .child(
            column()
                .w_full()
                .child(details.flex().flex_col().gap(theme.space(1.)))
                .child(buttons.w_full().flex().items_center().gap(theme.space(2.))),
        )
        .into_any_element()
}

fn picture(download: &DownloadState, cx: &mut App) -> Div {
    let gap = UiTheme::read(cx).space(2.);
    let radius = UiTheme::read(cx).radius.lg;
    let url = download.thumbnail.clone();
    let front = Thumbnail::new(part("thumbnail", download), url, ImageSize::Medium)
        .radius(radius)
        .cover();
    let root = div().relative().w_full().pb(gap);
    if Kind::of(download) != Kind::Playlist {
        return root.child(front);
    }
    // Drawn from the back to the front.
    root.mt(gap)
        .child(behind(download, StackLayer::Back, cx))
        .child(behind(download, StackLayer::Middle, cx))
        .child(front)
}

/// Peeks out over the top of a playlist's picture.
fn behind(download: &DownloadState, layer: StackLayer, cx: &mut App) -> Div {
    let url = download.thumbnail.clone().unwrap_or_default();
    let images = AppState::get(cx).images;
    // Once the front one is there, the others needn't be downloaded again.
    let picture = images.update(cx, |images, cx| {
        match images.get(&url, ImageSize::Medium, cx) {
            Picture::Ready(_) => images.get(&url, ImageSize::Stacked(layer), cx),
            other => other,
        }
    });
    let theme = UiTheme::read(cx);
    let (width, top) = match layer {
        StackLayer::Middle => (0.95, 1.),
        StackLayer::Back => (0.87, 2.),
    };
    div()
        .absolute()
        .top(-theme.space(top))
        .left(relative((1. - width) / 2.))
        .w(relative(width))
        .aspect_ratio(16. / 9.)
        .overflow_hidden()
        .rounded(theme.radius.lg)
        .border_1()
        .border_color(theme.colors.border)
        .bg(theme.colors.muted)
        .when_some(
            match picture {
                Picture::Ready(image) => Some(image),
                Picture::Loading | Picture::Failed => None,
            },
            |layer, image| {
                layer.child(
                    img(image)
                        .absolute()
                        .size_full()
                        .rounded(theme.radius.lg - px(1.))
                        .object_fit(ObjectFit::Cover),
                )
            },
        )
}

pub fn kind_icon(download: &DownloadState) -> LucideIcon {
    match Kind::of(download) {
        Kind::Playlist => LucideIcon::ListVideo,
        Kind::Video => LucideIcon::Video,
        Kind::Audio => LucideIcon::Music,
        Kind::Unknown => LucideIcon::File,
    }
}

fn file_label(download: &DownloadState, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let icon = kind_icon(download);
    let label = library::file_label(download);
    let processing = label.is_none() && download.record.download_status == "starting";
    let primary = theme.colors.primary;
    let symbol = if processing {
        Spinner::new(part("processing", download))
            .color(primary)
            .into_any_element()
    } else {
        lucide(icon)
            .flex_none()
            .size(theme.space(4.))
            .text_color(primary)
            .into_any_element()
    };
    let missing = if processing {
        "Processing..."
    } else {
        "Unknown"
    };
    text::xs(div(), theme)
        .w_full()
        .flex()
        .items_center()
        .justify_center()
        .gap(theme.space(2.))
        .px(theme.space(2.))
        .py(theme.space(1.))
        .rounded(theme.space(1.))
        .border_1()
        .border_color(theme.colors.border)
        .child(symbol)
        .child(label.unwrap_or_else(|| missing.into()))
}

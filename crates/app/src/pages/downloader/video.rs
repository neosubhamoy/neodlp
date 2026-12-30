//! What is known about the video, on the left side.

use super::state::Found;
use super::watch::{Watch, play_button};
use super::{extracted_from, heading, scroll_column};
use crate::images::ImageSize;
use crate::ui::theme::{UiTheme, primitives::text};
use crate::widgets::choice_card::creator;
use crate::widgets::thumbnail::Thumbnail;
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, Entity, ScrollHandle, Window, div, px};
use neodlp_core::logic::format;
use neodlp_core::logic::media::Media;

const UNKNOWN: &str = "unknown";

pub fn metadata(
    found: &Found,
    watch: &Entity<Watch>,
    scroll: &ScrollHandle,
    window: &Window,
    cx: &App,
) -> Div {
    let theme = UiTheme::read(cx);
    let video = &found.media;
    let title = video.title.as_deref().filter(|title| !title.is_empty());
    let play = Watch::can_play(video).then(|| {
        div()
            .absolute()
            .bottom(theme.space(2.))
            .right(theme.space(2.))
            .child(play_button(watch))
    });
    let content = div()
        .flex()
        .flex_col()
        .gap(theme.space(2.))
        .child(
            div()
                .relative()
                .child(
                    Thumbnail::new("video-thumbnail", video.thumbnail.clone(), ImageSize::Full)
                        .radius(theme.radius.lg),
                )
                .children(play),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(theme.space(1.))
                .child(title.unwrap_or("UNTITLED").to_owned())
                .child(muted(cx).child(creator(video).to_owned())),
        )
        .child(numbers(video, cx))
        .child(
            muted(cx)
                .flex()
                .items_center()
                .gap(theme.space(2.))
                .child(icon(LucideIcon::Calendar, cx))
                .child(match video.upload_date.as_deref() {
                    Some(date) if !date.is_empty() => format::release_date(date),
                    _ => UNKNOWN.into(),
                }),
        )
        .child(
            text::xs(div(), theme)
                .flex()
                .flex_wrap()
                .gap(theme.space(2.))
                .children(properties(video).into_iter().map(|property| {
                    div()
                        .px(theme.space(2.))
                        .py(theme.space(1.))
                        .rounded(theme.space(1.))
                        .border_1()
                        .border_color(theme.colors.border)
                        .child(property)
                })),
        )
        .child(extracted_from(video.extractor.as_deref(), cx));
    div()
        .w_full()
        .pr(theme.space(4.))
        .flex()
        .flex_col()
        .gap(theme.space(4.))
        .child(heading(LucideIcon::Info, "Metadata", cx).mt(theme.space(2.)))
        .child(scroll_column("metadata", scroll, content, window, cx))
}

fn muted(cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    text::xs(div(), theme).text_color(theme.colors.muted_foreground)
}

fn icon(icon: LucideIcon, cx: &App) -> gpui_kit::Svg {
    let theme = UiTheme::read(cx);
    lucide(icon)
        .flex_none()
        .size(theme.space(4.))
        .text_color(theme.colors.muted_foreground)
}

/// Duration, views and likes.
fn numbers(video: &Media, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    // yt-dlp reports 0 for what it doesn't know.
    let count = |count: Option<i64>| match count {
        Some(count) if count > 0 => format::count(count),
        _ => UNKNOWN.into(),
    };
    let duration = match video.duration_string.as_deref() {
        Some(duration) if !duration.is_empty() => format::duration_string(duration),
        _ => UNKNOWN.into(),
    };
    let number = |of: LucideIcon, text: String| {
        muted(cx)
            .flex()
            .items_center()
            .gap(theme.space(2.))
            .child(icon(of, cx))
            .child(text)
    };
    let line = || div().w(px(1.)).h(theme.space(4.)).bg(theme.colors.border);
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(theme.space(3.))
        .child(number(LucideIcon::Clock, duration))
        .child(line())
        .child(number(LucideIcon::Eye, count(video.view_count)))
        .child(line())
        .child(number(LucideIcon::ThumbsUp, count(video.like_count)))
}

fn properties(video: &Media) -> Vec<String> {
    let known = |text: &Option<String>| text.clone().filter(|text| !text.is_empty());
    let positive = |number: Option<f64>| number.filter(|number| *number > 0.);
    let subtitles = video.subtitles.as_ref().is_some_and(|all| !all.is_empty());
    [
        known(&video.resolution),
        positive(video.tbr).map(format::bitrate),
        positive(video.fps).map(|fps| format!("{fps} fps")),
        subtitles.then(|| "SUB".into()),
        known(&video.dynamic_range).filter(|range| range != "SDR"),
    ]
    .into_iter()
    .flatten()
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{open_found, settle, video};
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{TestAppContext, point};

    #[test]
    fn only_known_properties_are_listed() {
        assert_eq!(
            properties(&video()),
            [
                "1920x1080",
                &format::bitrate(4000.),
                "25 fps",
                "SUB",
                "HDR10"
            ]
        );
        let plain = Media {
            dynamic_range: Some("SDR".into()),
            fps: Some(0.),
            subtitles: Some(Default::default()),
            ..Default::default()
        };
        assert!(properties(&plain).is_empty());
    }

    #[gpui_kit::test]
    fn the_panels_keep_the_size_they_were_given(cx: &mut TestAppContext) {
        let (app, _, cx) = open_found(video(), cx);
        let bounds = cx.update(|window, _| window.find("panels").bounds());
        let at = |share: f32| {
            point(
                bounds.left() + bounds.size.width * share,
                bounds.top() + px(80.),
            )
        };
        cx.update(|window, cx| {
            window.find("metadata");
            window.drag(at(0.35), at(0.5), cx);
        });
        settle(cx);
        cx.update(|_, cx| {
            let shares = app.downloader.read(cx).shares;
            assert!((shares.video - 0.5).abs() < 0.01, "{shares:?}");
            assert_eq!(shares.playlist, 0.45);
        });
    }
}

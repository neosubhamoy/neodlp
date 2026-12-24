//! Choosing the playlist's videos, on the left side.

use super::state::{Downloader, Found};
use super::{extracted_from, fade, heading, list_height, spacer};
use crate::ui::switch::Switch;
use crate::ui::theme::{UiTheme, primitives::text};
use crate::widgets::choice_card::ChoiceCard;
use gpui_icons::LucideIcon;
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, Entity, ListState, Window, div, list, px};
use neodlp_core::logic::media::Media;

/// The positions of the videos that can be downloaded; yt-dlp leaves out the others.
pub fn available(playlist: &Media) -> Vec<u32> {
    (1..)
        .zip(&playlist.entries)
        .filter_map(|(position, entry)| {
            let entry = entry.as_ref()?;
            Some(entry.playlist_index.unwrap_or(position))
        })
        .collect()
}

/// The list's items: the playlist's name, the videos, and where it is from.
pub fn list_items(playlist: &Media) -> usize {
    available(playlist).len() + 2
}

pub fn videos(
    downloader: &Entity<Downloader>,
    found: &Found,
    state: &ListState,
    window: &Window,
    cx: &App,
) -> Div {
    let theme = UiTheme::read(cx);
    let positions = available(&found.media);
    let selected = &downloader.read(cx).selection().playlist_items;
    let first = found.media.entries.iter().flatten().next();
    let total = match first.and_then(|video| video.n_entries) {
        Some(total) => total.to_string(),
        None => positions.len().to_string(),
    };
    let every = positions.clone();
    let select_all = downloader.clone();
    let top = state.logical_scroll_top();
    let scrolled = if top.item_ix > 0 {
        px(f32::MAX)
    } else {
        top.offset_in_item
    };
    let (from, media) = (downloader.clone(), found.media.clone());
    let height = list_height(window);
    div()
        .w_full()
        .pr(theme.space(4.))
        .flex()
        .flex_col()
        .gap(theme.space(4.))
        .child(
            div()
                .mt(theme.space(2.))
                .flex()
                .items_center()
                .justify_between()
                .child(heading(
                    LucideIcon::ListVideo,
                    format!("Playlist ({total})"),
                    cx,
                ))
                .child(
                    Switch::new("select-all-videos")
                        .aria_label("Select all videos")
                        .checked(selected.len() == positions.len())
                        .disabled(positions.len() <= 1)
                        .on_change(move |all, _, cx| {
                            let positions = if *all {
                                every.clone()
                            } else {
                                every[..1].to_vec()
                            };
                            select_all.update(cx, |downloader, cx| {
                                downloader.select(
                                    |selection| selection.choose_playlist_items(positions),
                                    cx,
                                )
                            })
                        }),
                ),
        )
        .child(
            div()
                .relative()
                .child(
                    list(state.clone(), move |index, window, cx| {
                        item(index, &positions, &from, &media, window, cx).into_any_element()
                    })
                    .w_full()
                    .h(height),
                )
                .child(fade(scrolled, height, cx)),
        )
}

fn item(
    index: usize,
    positions: &[u32],
    downloader: &Entity<Downloader>,
    playlist: &Media,
    window: &Window,
    cx: &App,
) -> Div {
    let theme = UiTheme::read(cx);
    let first = playlist.entries.iter().flatten().next();
    if index == 0 {
        return header(first, cx);
    }
    let Some(position) = positions.get(index - 1).copied() else {
        let extractor = first.and_then(|video| video.extractor.as_deref());
        return div().child(extracted_from(extractor, cx)).child(spacer(cx));
    };
    let Some(video) = playlist.entry(position) else {
        return div();
    };
    let selected = &downloader.read(cx).selection().playlist_items;
    let downloader = downloader.clone();
    div().w_full().pb(theme.space(2.)).child(
        ChoiceCard::video(("video", position as usize), video, window, cx)
            .multiple(true)
            .selected(selected.contains(&position))
            .on_click(move |_, cx| {
                downloader.update(cx, |downloader, cx| downloader.toggle_video(position, cx))
            }),
    )
}

fn header(first: Option<&Media>, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let known = |of: fn(&Media) -> &Option<String>| {
        first
            .and_then(|video| of(video).clone())
            .filter(|text| !text.is_empty())
    };
    let title = known(|video| &video.playlist_title).unwrap_or_else(|| "UNTITLED".into());
    let creator = known(|video| &video.playlist_creator)
        .or_else(|| known(|video| &video.playlist_channel))
        .or_else(|| known(|video| &video.playlist_uploader))
        .unwrap_or_else(|| "unknown".into());
    div()
        .w_full()
        .pb(theme.space(4.))
        .flex()
        .flex_col()
        .gap(theme.space(1.))
        .child(title)
        .child(
            text::xs(div(), theme)
                .text_color(theme.colors.muted_foreground)
                .child(creator),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AppState;
    use crate::testing::{open_found, playlist, settle};
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{ElementId, ScrollDelta, TestAppContext, VisualTestContext, point};

    fn click(id: impl Into<ElementId>, cx: &mut VisualTestContext) {
        cx.update(|window, cx| window.click(id, cx));
        settle(cx);
    }

    fn selected(app: &AppState, cx: &mut VisualTestContext) -> Vec<u32> {
        cx.update(|_, cx| app.downloader.read(cx).selection().playlist_items.clone())
    }

    #[test]
    fn unavailable_videos_are_left_out() {
        let mut media = playlist(4);
        media.entries[1] = None;
        media.entries[3].as_mut().unwrap().playlist_index = None;
        assert_eq!(available(&media), [1, 3, 4]);
    }

    #[gpui_kit::test]
    fn videos_are_chosen_one_by_one_or_all_at_once(cx: &mut TestAppContext) {
        let (app, _, cx) = open_found(playlist(3), cx);
        click(("video", 1usize), cx);
        assert_eq!(selected(&app, cx), [1], "one has to stay");
        click(("video", 3usize), cx);
        assert_eq!(selected(&app, cx), [1, 3]);
        click("select-all-videos", cx);
        assert_eq!(selected(&app, cx), [1, 2, 3]);
        click("select-all-videos", cx);
        assert_eq!(selected(&app, cx), [1]);
    }

    #[gpui_kit::test]
    fn all_of_one_video_is_nothing_to_switch(cx: &mut TestAppContext) {
        let (app, _, cx) = open_found(playlist(1), cx);
        click("select-all-videos", cx);
        assert_eq!(selected(&app, cx), [1]);
    }

    #[gpui_kit::test]
    fn only_the_visible_part_of_a_long_playlist_is_built(cx: &mut TestAppContext) {
        let (_, _, cx) = open_found(playlist(500), cx);
        let has = |cx: &mut VisualTestContext, position: usize| {
            cx.update(|window, _| window.try_find(("video", position)).is_some())
        };
        assert!(has(cx, 1) && !has(cx, 100));
        let down = ScrollDelta::Pixels(point(px(0.), px(-1000000.)));
        cx.update(|window, cx| window.scroll(("video", 1usize), down, cx));
        settle(cx);
        assert!(has(cx, 500) && !has(cx, 100));
    }
}

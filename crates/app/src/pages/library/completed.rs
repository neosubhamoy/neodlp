//! The downloads that are done, a few per page.

use super::card::{card, part};
use super::state::{Library, Show};
use crate::pages::WIDE;
use crate::state::AppState;
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::theme::{UiTheme, primitives::text};
use crate::ui::tooltip::{AnchoredTooltip as _, text_tooltip};
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Div, TestSupportExt as _, Window, div, px};
use neodlp_core::downloader::repo::DownloadState;
use neodlp_core::logic::library::{self, Badge, BadgeKind, Kind, badges, is_completed};
use std::rc::Rc;

pub const PER_PAGE: usize = 5;

/// The latest first.
pub fn completed(cx: &App) -> Vec<DownloadState> {
    let downloads = AppState::get(cx).downloads;
    let mut completed: Vec<_> = downloads
        .read(cx)
        .iter()
        .filter(|download| is_completed(download))
        .map(|download| download.state.clone())
        .collect();
    completed.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    completed
}

type Remove = Rc<dyn Fn(&str, &mut Window, &mut App)>;

pub fn completed_download(
    download: &DownloadState,
    remove: Remove,
    window: &Window,
    cx: &mut App,
) -> AnyElement {
    let theme = UiTheme::read(cx);
    let [channel, host] = library::origin(download);
    let primary = theme.colors.primary;
    let origin = muted(cx)
        .flex()
        .flex_wrap()
        .gap(theme.space(1.))
        .child(channel.to_owned())
        .child(div().text_color(primary).child("•"))
        .child(host.to_owned());
    let mut details = div()
        .child(text::sm(div(), theme).child(library::title(download).to_owned()))
        .child(origin)
        .child(numbers(download, cx));
    if window.viewport_size().width >= WIDE {
        let badges = badges(download);
        let badges = badges.into_iter().enumerate();
        details = details.child(
            text::xs(div(), theme)
                .mt(theme.space(1.))
                .flex()
                .flex_wrap()
                .items_center()
                .gap(theme.space(2.))
                .children(badges.map(|(index, badge)| badge_box(badge, index, cx))),
        );
    }
    card(download, details, buttons(download, remove, cx), cx)
}

fn muted(cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    text::xs(div(), theme).text_color(theme.colors.muted_foreground)
}

fn numbers(download: &DownloadState, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let number = |icon: LucideIcon, text: String| {
        muted(cx)
            .flex()
            .items_center()
            .gap(theme.space(2.))
            .child(
                lucide(icon)
                    .flex_none()
                    .size(theme.space(4.))
                    .text_color(theme.colors.muted_foreground),
            )
            .child(text)
    };
    let line = || div().w(px(1.)).h(theme.space(4.)).bg(theme.colors.border);
    let length = match Kind::of(download) {
        Kind::Playlist => LucideIcon::ListVideo,
        _ => LucideIcon::Clock,
    };
    let file = match Kind::of_file(download) {
        Kind::Audio => LucideIcon::FileHeadphone,
        Kind::Unknown => LucideIcon::FileQuestionMark,
        Kind::Video | Kind::Playlist => LucideIcon::FileVideoCamera,
    };
    div()
        .mt(theme.space(1.))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(theme.space(3.))
        .child(number(length, library::length(download)))
        .child(line())
        .child(number(file, library::file_size(download)))
        .child(line())
        .child(number(LucideIcon::AudioLines, library::bitrate(download)))
}

fn badge_box(badge: Badge, index: usize, cx: &App) -> AnyElement {
    let theme = UiTheme::read(cx);
    let icon = match badge.kind {
        BadgeKind::Playlist => Some(LucideIcon::ListVideo),
        BadgeKind::Trimmed => Some(LucideIcon::Scissors),
        BadgeKind::Plain => None,
    };
    div()
        .id(("badge", index))
        .test_support()
        .aria_label(badge.text.clone())
        .px(theme.space(2.))
        .py(theme.space(1.))
        .flex()
        .items_center()
        .gap(theme.space(2.))
        .rounded(theme.space(1.))
        .border_1()
        .border_color(theme.colors.border)
        .children(icon.map(|icon| {
            lucide(icon)
                .size(theme.space(4.))
                .text_color(theme.colors.foreground)
        }))
        .child(badge.text)
        .when_some(badge.details, |badge, details| {
            badge.anchored_tooltip(move |_, cx| text_tooltip(details.clone().into(), cx))
        })
        .into_any_element()
}

fn buttons(download: &DownloadState, remove: Remove, cx: &App) -> Div {
    let app = AppState::get(cx);
    let button = |name: &str, label: &'static str, icon| {
        Button::new(part(name, download))
            .size(ButtonSize::Sm)
            .variant(ButtonVariant::Outline)
            .icon(icon)
            .label(label)
    };
    let id = &download.record.download_id;
    let library = |act: fn(&mut Library, &str, &mut gpui_kit::Context<Library>)| {
        let (library, id) = (app.library.clone(), id.clone());
        move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut App| {
            library.update(cx, |library, cx| act(library, &id, cx))
        }
    };
    let removed = id.clone();
    div()
        .child(
            button("open", "Open", LucideIcon::Play)
                .variant(ButtonVariant::Default)
                .on_click(library(|library, id, cx| library.show(id, Show::File, cx))),
        )
        // A sandboxed app can't reach the file manager.
        .when(!app.environment.flatpak, |buttons| {
            buttons.child(
                button("reveal", "Reveal", LucideIcon::FolderInput).on_click(library(
                    |library, id, cx| library.show(id, Show::Folder, cx),
                )),
            )
        })
        .child(
            button("search", "Search", LucideIcon::Search)
                .on_click(library(|library, id, cx| library.search(id, cx))),
        )
        .child(
            button("remove", "Remove", LucideIcon::Trash2)
                .variant(ButtonVariant::Destructive)
                .on_click(move |_, window, cx| remove(&removed, window, cx)),
        )
}

#[cfg(test)]
mod tests {
    use crate::state::{AppState, Page, ToastKind};
    use crate::testing::{FakeBackend, download, open_library, settle};
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{SharedString, TestAppContext, VisualTestContext, px, size};
    use neodlp_core::downloader::repo::DownloadState;

    fn completed(id: &str) -> DownloadState {
        let mut download = download(id, "completed");
        download.url = format!("https://example.com/{id}");
        download.record.filepath = Some(format!("/downloads/{id}.mp4"));
        download
    }

    fn click(id: impl Into<SharedString>, cx: &mut VisualTestContext) {
        let id = id.into();
        cx.update(|window, cx| window.click(id, cx));
        settle(cx);
    }

    fn has(id: impl Into<SharedString>, cx: &mut VisualTestContext) -> bool {
        let id = id.into();
        cx.update(|window, _| window.try_find(id).is_some())
    }

    fn last_toast(app: &AppState, cx: &mut VisualTestContext) -> (ToastKind, String, String) {
        cx.update(|_, cx| {
            let toast = app.toasts.read(cx).iter().last().unwrap().clone();
            (toast.kind, toast.title.into(), toast.description.into())
        })
    }

    #[gpui_kit::test]
    fn the_latest_come_first_five_at_a_time(cx: &mut TestAppContext) {
        let downloads = (1..=7).map(|i| DownloadState {
            updated_at: Some(format!("2026-12-24 10:00:0{i}")),
            ..completed(&i.to_string())
        });
        let mut downloads: Vec<_> = downloads.collect();
        downloads.push(download("8", "paused"));
        let (app, _, cx) = open_library(downloads, cx);
        cx.update(|window, _| {
            window.find_by_label("Completed (7)");
            window.find_by_label("Incomplete (1)");
        });
        assert!(has("download-7", cx) && has("download-3", cx));
        assert!(!has("download-2", cx) && !has("download-8", cx));
        click("page-2", cx);
        assert!(has("download-2", cx) && has("download-1", cx) && !has("download-3", cx));

        // The last page may go away.
        cx.update(|_, cx| {
            app.downloads.update(cx, |downloads, cx| {
                for id in ["1", "2"] {
                    downloads.apply(crate::state::Change::Removed(id.into()));
                }
                cx.notify();
            })
        });
        settle(cx);
        assert!(has("download-7", cx) && !has("page-1", cx));
    }

    #[gpui_kit::test]
    fn files_are_opened_and_revealed_if_they_exist(cx: &mut TestAppContext) {
        let (app, backend, cx) = open_library(vec![completed("a")], cx);
        click("open-a", cx);
        assert_eq!(last_toast(&app, cx).1, "Opening file");
        click("reveal-a", cx);
        assert_eq!(last_toast(&app, cx).1, "Revealing file");
        backend.file_exists.set(false);
        click("open-a", cx);
        assert_eq!(
            last_toast(&app, cx),
            (
                ToastKind::Info,
                "File unavailable".into(),
                "The file you are trying to open does not exist.".into()
            )
        );
        let shown = backend.calls();
        let shown: Vec<_> = shown
            .iter()
            .filter(|call| call.starts_with("show"))
            .collect();
        assert_eq!(
            shown,
            ["show File /downloads/a.mp4", "show Folder /downloads/a.mp4"]
        );
    }

    #[gpui_kit::test]
    fn searching_again_goes_to_the_downloader(cx: &mut TestAppContext) {
        let (app, backend, cx) = open_library(vec![completed("a")], cx);
        click("search-a", cx);
        cx.update(|_, cx| assert_eq!(*app.page.read(cx), Page::Downloader));
        cx.update(|_, cx| {
            let mut toasts = app.toasts.read(cx).iter();
            assert!(toasts.any(|toast| toast.title == "Initiating Video Search"));
        });
        let search = "fetch_metadata https://example.com/a".to_string();
        assert!(backend.calls().contains(&search));
    }

    fn removals(backend: &FakeBackend) -> Vec<String> {
        let calls = backend.calls().into_iter();
        calls.filter(|call| call.starts_with("remove")).collect()
    }

    #[gpui_kit::test]
    fn removing_asks_first_and_keeps_the_file(cx: &mut TestAppContext) {
        let (app, backend, cx) = open_library(vec![completed("a")], cx);
        click("remove-a", cx);
        click("delete-files", cx);
        click("remove-no", cx);
        assert!(removals(&backend).is_empty());

        // The answer to the last question isn't remembered: it would delete a file.
        click("remove-a", cx);
        click("remove-yes", cx);
        assert_eq!(removals(&backend), ["remove_download a delete=false"]);
        assert_eq!(
            last_toast(&app, cx),
            (
                ToastKind::Success,
                "Removed from downloads".into(),
                "The download for \"Video a\" has been removed successfully.".into()
            )
        );
    }

    #[gpui_kit::test]
    fn the_file_can_be_deleted_too(cx: &mut TestAppContext) {
        let (app, backend, cx) = open_library(vec![completed("a")], cx);
        *backend.answer.borrow_mut() = Err("in use".into());
        for expected in ["Failed to delete download", "Deleted from downloads"] {
            click("remove-a", cx);
            click("delete-files", cx);
            click("remove-yes", cx);
            assert_eq!(last_toast(&app, cx).1, expected);
            *backend.answer.borrow_mut() = Ok(());
        }
        assert_eq!(removals(&backend), ["remove_download a delete=true"; 2]);
    }

    #[gpui_kit::test]
    fn the_name_of_the_box_checks_it_too(cx: &mut TestAppContext) {
        let (_, backend, cx) = open_library(vec![completed("a")], cx);
        for (clicks, delete) in [(1, true), (2, false)] {
            click("remove-a", cx);
            for _ in 0..clicks {
                click("delete-files-label", cx);
            }
            click("remove-yes", cx);
            let expected = format!("remove_download a delete={delete}");
            assert_eq!(removals(&backend).last(), Some(&expected));
        }
    }

    #[gpui_kit::test]
    fn badges_need_a_wide_window(cx: &mut TestAppContext) {
        let mut video = completed("a");
        video.record.vcodec = Some("av01".into());
        let (_, _, cx) = open_library(vec![video], cx);
        assert!(cx.update(|window, _| window.try_find(("badge", 0usize)).is_none()));
        cx.simulate_resize(size(px(1400.), px(900.)));
        settle(cx);
        cx.update(|window, _| {
            window.find_by_label("AV01");
        });
    }

    #[gpui_kit::test]
    fn an_empty_library_leads_to_the_downloader(cx: &mut TestAppContext) {
        let (app, _, cx) = open_library(Vec::new(), cx);
        click("new-download", cx);
        cx.update(|_, cx| assert_eq!(*app.page.read(cx), Page::Downloader));
    }
}

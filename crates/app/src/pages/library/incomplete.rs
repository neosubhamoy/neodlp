//! The downloads that run, wait, were paused or failed.

use super::card::{card, part};
use super::state::Action;
use crate::state::AppState;
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::progress::Progress as ProgressBar;
use crate::ui::spinner::Spinner;
use crate::ui::theme::{UiTheme, primitives::text};
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Div, TestSupportExt as _, div};
use neodlp_core::logic::events::Download;
use neodlp_core::logic::library::{self, Progress};

pub fn incomplete_download(download: &Download, cx: &mut App) -> AnyElement {
    let theme = UiTheme::read(cx);
    let details = div()
        .child(text::sm(div(), theme).child(library::title(download).to_owned()))
        .children(progress(download, cx))
        .child(status(download, cx));
    card(download, details, buttons(download, cx), cx)
}

fn progress(download: &Download, cx: &App) -> Option<AnyElement> {
    let bar = ProgressBar::new(part("progress", download)).label("Progress");
    let theme = UiTheme::read(cx);
    let (percent, item, size) = match library::progress(download) {
        Progress::None => return None,
        Progress::Indeterminate => return Some(bar.w_full().into_any_element()),
        Progress::Known {
            percent,
            item,
            size,
        } => (percent, item, size),
    };
    let label = |text: String| div().flex_none().whitespace_nowrap().child(text);
    let row = text::sm(div(), theme)
        .w_full()
        .flex()
        .items_center()
        .gap(theme.space(2.))
        .children(item.map(label))
        .child(label(format!("{percent}%")))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .mt(theme.space(0.8))
                .child(bar.value(percent)),
        )
        .children(size.map(label));
    Some(row.into_any_element())
}

fn status(download: &Download, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let debug = AppState::get(cx)
        .settings
        .read(cx)
        .values
        .downloads
        .debug_mode;
    let errored = download.record.download_status == "errored";
    let red = theme.colors.destructive;
    let parts = library::status(download, debug);
    let row = || div().flex().items_center().gap(theme.space(1.));
    text::xs(row(), theme)
        .id(part("status", download))
        .test_support()
        .aria_label(parts.join(" • "))
        .flex_wrap()
        .text_color(theme.colors.muted_foreground)
        .children(parts.into_iter().enumerate().map(|(index, part)| {
            let first = index == 0;
            row()
                .when(first && errored, |part| {
                    let icon = lucide(LucideIcon::Info).size(theme.space(3.));
                    part.text_color(red).child(icon.text_color(red))
                })
                .when(!first, |part| {
                    part.child(div().text_color(theme.colors.primary).child("•"))
                })
                .child(part)
        }))
        .map(|status| div().child(status))
}

fn buttons(download: &Download, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let library = AppState::get(cx).library;
    let id = &download.record.download_id;
    let status = download.record.download_status.as_str();
    let busy = library.read(cx).action(id);
    let button = |action: Action| {
        let (name, icon, label, working) = match action {
            Action::Pause => ("pause", LucideIcon::Pause, "Pause", "Pausing"),
            Action::Resume => ("resume", LucideIcon::Play, "Resume", "Resuming"),
            Action::Retry => ("retry", LucideIcon::RotateCw, "Retry", "Retrying"),
            Action::Cancel => ("cancel", LucideIcon::X, "Cancel", "Canceling"),
        };
        let cancels = action == Action::Cancel;
        let color = if cancels {
            theme.colors.destructive
        } else {
            theme.colors.primary_foreground
        };
        let (library, id) = (library.clone(), id.clone());
        Button::new(part(name, download))
            .size(ButtonSize::Sm)
            .when(cancels, |button| button.variant(ButtonVariant::Destructive))
            .disabled(busy.is_some())
            .map(|button| {
                if busy == Some(action) {
                    let spinner = Spinner::new(part("working", download)).color(color);
                    button.aria_label(working).child(spinner).child(working)
                } else {
                    button.icon(icon).label(label)
                }
            })
            .on_click(move |_, _, cx| {
                library.update(cx, |library, cx| library.act(&id, action, cx))
            })
    };
    let first = match status {
        "paused" => button(Action::Resume),
        "errored" => button(Action::Retry),
        _ => button(Action::Pause).disabled(busy.is_some() || status != "downloading"),
    };
    let cancel = button(Action::Cancel).disabled(busy.is_some() || status == "starting");
    div().child(first).child(cancel)
}

#[cfg(test)]
mod tests {
    use crate::pages::library::state::Tab;
    use crate::state::{AppState, Change};
    use crate::testing::{FakeBackend, download, open_library, settle};
    use futures::channel::oneshot;
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{SharedString, TestAppContext, VisualTestContext};
    use neodlp_core::downloader::manager::ProgressEvent;
    use neodlp_core::downloader::repo::DownloadState;
    use std::rc::Rc;

    fn open(
        downloads: Vec<DownloadState>,
        cx: &mut TestAppContext,
    ) -> (AppState, Rc<FakeBackend>, &mut VisualTestContext) {
        let (app, backend, cx) = open_library(downloads, cx);
        cx.update(|_, cx| {
            app.library
                .update(cx, |library, cx| library.select_tab(Tab::Incomplete, cx))
        });
        settle(cx);
        (app, backend, cx)
    }

    fn click(id: impl Into<SharedString>, cx: &mut VisualTestContext) {
        let id = id.into();
        cx.update(|window, cx| window.click(id, cx));
        settle(cx);
    }

    fn shows(label: &str, cx: &mut VisualTestContext) {
        cx.update(|window, _| {
            window.find_by_label(label);
        });
    }

    fn asked(backend: &FakeBackend) -> Vec<String> {
        let calls = backend.calls().into_iter();
        calls.filter(|call| call.contains("_download ")).collect()
    }

    fn last_toast(app: &AppState, cx: &mut VisualTestContext) -> String {
        cx.update(|_, cx| {
            let toast = app.toasts.read(cx).iter().last().cloned();
            toast.map_or(String::new(), |toast| toast.title.into())
        })
    }

    #[gpui_kit::test]
    fn each_state_has_its_buttons(cx: &mut TestAppContext) {
        let all = ["downloading", "queued", "starting", "paused", "errored"];
        let (_, backend, cx) = open(all.map(|status| download(status, status)).into(), cx);
        for id in ["pause-queued", "pause-starting", "cancel-starting"] {
            click(id, cx);
        }
        assert!(asked(&backend).is_empty(), "these are disabled");
        for id in [
            "pause-downloading",
            "resume-paused",
            "retry-errored",
            "cancel-queued",
        ] {
            click(id, cx);
        }
        assert_eq!(
            asked(&backend),
            [
                "pause_download downloading",
                "resume_download paused",
                "resume_download errored",
                "cancel_download queued"
            ]
        );
        shows("Errored • ID: ERRORED", cx);
    }

    #[gpui_kit::test]
    fn it_does_one_thing_at_a_time(cx: &mut TestAppContext) {
        let (app, backend, cx) = open(vec![download("a", "downloading")], cx);
        let (finish, hold) = oneshot::channel();
        *backend.hold_answer.borrow_mut() = Some(hold);
        click("cancel-a", cx);
        shows("Canceling", cx);
        click("cancel-a", cx);
        click("pause-a", cx);
        assert_eq!(asked(&backend), ["cancel_download a"]);
        assert_eq!(last_toast(&app, cx), "");
        let _ = finish.send(());
        settle(cx);
        assert_eq!(last_toast(&app, cx), "Canceled Download");
    }

    #[gpui_kit::test]
    fn failures_are_told(cx: &mut TestAppContext) {
        let all = ["downloading", "paused", "errored"];
        let (app, backend, cx) = open(all.map(|status| download(status, status)).into(), cx);
        *backend.answer.borrow_mut() = Err("busy".into());
        for (button, title) in [
            ("pause-downloading", "Failed to Pause Download"),
            ("resume-paused", "Failed to Resume Download"),
            ("retry-errored", "Failed to Restart Download"),
            ("cancel-errored", "Failed to Cancel Download"),
        ] {
            click(button, cx);
            assert_eq!(last_toast(&app, cx), title);
        }
    }

    #[gpui_kit::test]
    fn progress_is_live(cx: &mut TestAppContext) {
        let (app, _, cx) = open(vec![download("a", "downloading")], cx);
        shows("Downloading", cx);
        assert!(cx.update(|window, _| window.try_find_by_label("Progress").is_none()));
        cx.update(|_, cx| {
            app.downloads.update(cx, |downloads, cx| {
                downloads.apply(Change::Progress(ProgressEvent {
                    download_id: "a".into(),
                    status: Some("downloading".into()),
                    item: None,
                    progress: Some(42.5),
                    speed: Some(2048.),
                    downloaded: Some(1),
                    total: Some(2),
                    eta: Some(75),
                    frame: None,
                    fps: None,
                }));
                cx.notify();
            });
            app.settings.update(cx, |settings, cx| {
                settings.values.downloads.debug_mode = true;
                cx.notify();
            });
        });
        settle(cx);
        shows("Progress", cx);
        shows("Downloading • ID: A • Speed: 2.00 KB/s • ETA: 01:15", cx);
    }

    #[gpui_kit::test]
    fn all_can_be_stopped_the_waiting_ones_first(cx: &mut TestAppContext) {
        let all = ["downloading", "paused", "starting", "queued", "completed"];
        let (app, backend, cx) = open(all.map(|status| download(status, status)).into(), cx);
        shows("Incomplete, 3 ongoing", cx);
        click("stop-all", cx);
        click("stop-no", cx);
        assert!(asked(&backend).is_empty());
        click("stop-all", cx);
        click("stop-yes", cx);
        assert_eq!(
            asked(&backend),
            [
                "pause_download queued",
                "pause_download downloading",
                "pause_download starting"
            ]
        );
        assert_eq!(last_toast(&app, cx), "Stopped ongoing downloads");

        *backend.answer.borrow_mut() = Err("busy".into());
        click("stop-all", cx);
        click("stop-yes", cx);
        assert_eq!(last_toast(&app, cx), "Failed to stop download");
    }

    #[gpui_kit::test]
    fn there_may_be_nothing_to_stop(cx: &mut TestAppContext) {
        let (_, _, cx) = open(vec![download("a", "paused")], cx);
        shows("Incomplete (1)", cx);
        click("stop-all", cx);
        assert!(cx.update(|window, _| window.try_find("stop-yes").is_none()));
    }

    #[gpui_kit::test]
    fn nothing_incomplete(cx: &mut TestAppContext) {
        let (_, _, cx) = open(vec![download("a", "completed")], cx);
        cx.update(|window, _| {
            window.find("new-download");
        });
    }
}

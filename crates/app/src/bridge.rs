//! Carries what the backend reports to the UI's state.

use crate::lifecycle;
use crate::state::{AppState, Change, ToastKind};
use gpui_kit::{App, SystemNotification, Task};
use neodlp_core::downloader::repo::DownloadState;
use neodlp_core::events::{CoreEvent, EventReceiver};
use neodlp_core::logic::events::{Finished, completion_message, failure_message};

/// Applies events until the backend is gone. Everything that has piled up is applied in one go, so
/// a burst causes one repaint.
pub fn listen(mut events: EventReceiver, cx: &mut App) -> Task<()> {
    cx.spawn(async move |cx| {
        while let Some(first) = events.recv().await {
            let mut burst = vec![first];
            while let Ok(event) = events.try_recv() {
                burst.push(event);
            }
            cx.update(|cx| apply(merge(burst), cx));
        }
    })
}

/// Keeps only the latest progress of each download between its other events. The order of
/// everything else stays.
fn merge(events: Vec<CoreEvent>) -> Vec<CoreEvent> {
    let mut merged: Vec<Option<CoreEvent>> = Vec::with_capacity(events.len());
    for mut event in events {
        if let CoreEvent::Progress(new) = &mut event {
            let earlier = merged
                .iter_mut()
                .rev()
                .find(|slot| concerns(slot.as_ref(), &new.download_id));
            if let Some(slot) = earlier
                && let Some(CoreEvent::Progress(old)) = slot
            {
                // Only sent when it changes.
                new.item = new.item.take().or_else(|| old.item.take());
                *slot = None;
            }
        }
        merged.push(Some(event));
    }
    merged.into_iter().flatten().collect()
}

fn concerns(event: Option<&CoreEvent>, download_id: &str) -> bool {
    match event {
        Some(CoreEvent::Progress(progress)) => progress.download_id == download_id,
        Some(CoreEvent::DownloadState(state)) => state.record.download_id == download_id,
        Some(CoreEvent::Removed(id)) => id == download_id,
        _ => false,
    }
}

fn apply(events: Vec<CoreEvent>, cx: &mut App) {
    let app = AppState::get(cx);
    for event in events {
        match event {
            CoreEvent::DownloadState(state) => {
                if let Some(finished) = change_downloads(&app, Change::State(state.clone()), cx) {
                    announce(&app, &state, finished, cx);
                }
            }
            CoreEvent::Progress(progress) => {
                change_downloads(&app, Change::Progress(progress), cx);
            }
            CoreEvent::Removed(id) => {
                change_downloads(&app, Change::Removed(id), cx);
            }
            CoreEvent::Log {
                level,
                source,
                message,
            } => app.log(level, &source, message, cx),
            CoreEvent::PotState(status) => app.tools.update(cx, |tools, cx| {
                tools.pot = status;
                cx.notify();
            }),
            CoreEvent::WsState(status) => app.tools.update(cx, |tools, cx| {
                tools.extension_server = Some(status);
                cx.notify();
            }),
            CoreEvent::Integration(access) => app.tools.update(cx, |tools, cx| {
                tools.integrations.insert(access.integration, access);
                cx.notify();
            }),
            CoreEvent::ExtensionRequest { id, request } => {
                lifecycle::extension_request(id, &request, cx)
            }
        }
    }
}

fn change_downloads(app: &AppState, change: Change, cx: &mut App) -> Option<Finished> {
    app.downloads.update(cx, |downloads, cx| {
        cx.notify();
        downloads.apply(change)
    })
}

fn announce(app: &AppState, download: &DownloadState, finished: Finished, cx: &mut App) {
    match finished {
        Finished::Completed => {
            let title = "Download Completed";
            let message = completion_message(download);
            let settings = &app.settings.read(cx).values;
            if settings.enable_notifications && settings.download_completion_notification {
                notify(
                    &format!("completed-{}", download.record.download_id),
                    title,
                    &message,
                    cx,
                );
            }
            app.toast(ToastKind::Success, title, message, cx);
        }
        Finished::Errored => {
            app.toast(
                ToastKind::Error,
                "Download Failed",
                failure_message(download),
                cx,
            );
        }
    }
}

/// Shows a notification of the desktop. A newer one with the same `tag` replaces it.
pub fn notify(tag: &str, title: &str, body: &str, cx: &App) {
    cx.show_system_notification(SystemNotification {
        tag: tag.to_string().into(),
        title: title.to_string().into(),
        body: body.to_string().into(),
        actions: Vec::new(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{AppState, Environment, ToastKind};
    use crate::testing::{FakeBackend, download};
    use gpui_kit::TestAppContext;
    use neodlp_core::downloader::manager::{LogLevel, ProgressEvent};
    use neodlp_core::tools::pot::PotStatus;
    use std::rc::Rc;

    fn progress(id: &str, percent: f64, item: Option<&str>) -> CoreEvent {
        CoreEvent::Progress(ProgressEvent {
            download_id: id.into(),
            status: Some("downloading".into()),
            item: item.map(Into::into),
            progress: Some(percent),
            speed: None,
            downloaded: None,
            total: None,
            eta: None,
            frame: None,
            fps: None,
        })
    }

    fn state(id: &str, status: &str) -> CoreEvent {
        CoreEvent::DownloadState(Box::new(download(id, status)))
    }

    fn describe(events: &[CoreEvent]) -> Vec<String> {
        let describe = |event: &CoreEvent| match event {
            CoreEvent::Progress(p) => {
                format!(
                    "{} {} {}",
                    p.download_id,
                    p.progress.unwrap(),
                    p.item.as_deref().unwrap_or("-")
                )
            }
            CoreEvent::DownloadState(s) => {
                format!("{} {}", s.record.download_id, s.record.download_status)
            }
            CoreEvent::Removed(id) => format!("{id} removed"),
            other => format!("{other:?}"),
        };
        events.iter().map(describe).collect()
    }

    #[test]
    fn a_burst_of_progress_becomes_the_latest_of_each_download() {
        let merged = merge(vec![
            progress("a", 1.0, Some("1/3")),
            progress("b", 5.0, None),
            progress("a", 2.0, None),
            progress("a", 3.0, None),
        ]);
        // The item only comes along when it changes, so it must survive.
        assert_eq!(describe(&merged), ["b 5 -", "a 3 1/3"]);
    }

    #[test]
    fn progress_never_moves_past_a_status_change_of_its_download() {
        let merged = merge(vec![
            progress("a", 1.0, None),
            state("a", "paused"),
            progress("a", 2.0, None),
            state("b", "completed"),
            progress("a", 3.0, None),
            CoreEvent::Removed("a".into()),
        ]);
        assert_eq!(
            describe(&merged),
            ["a 1 -", "a paused", "b completed", "a 3 -", "a removed"]
        );
    }

    fn app(cx: &mut TestAppContext) -> AppState {
        let backend: Rc<dyn crate::backend::Backend> = FakeBackend::new(Default::default());
        cx.update(|cx| {
            cx.set_app_identity("test", "Test");
            AppState::install(backend, Environment::test(), cx)
        })
    }

    #[gpui_kit::test]
    fn events_reach_the_state(cx: &mut TestAppContext) {
        let app = app(cx);
        cx.update(|cx| {
            app.downloads.update(cx, |downloads, _| {
                downloads.set_loaded(vec![download("a", "downloading")])
            });
            apply(
                vec![
                    progress("a", 50.0, None),
                    CoreEvent::PotState(PotStatus {
                        running: true,
                        ..Default::default()
                    }),
                    CoreEvent::Log {
                        level: LogLevel::Error,
                        source: "YT-DLP".into(),
                        message: "oops".into(),
                    },
                ],
                cx,
            );
            assert_eq!(
                app.downloads.read(cx).get("a").unwrap().record.progress,
                Some(50.0)
            );
            assert!(app.tools.read(cx).pot.running);
            let logs = app.logs.read(cx);
            assert_eq!(
                logs.iter().map(|l| l.message.as_str()).collect::<Vec<_>>(),
                ["oops"]
            );
        });
    }

    #[gpui_kit::test]
    fn finished_downloads_are_announced_once(cx: &mut TestAppContext) {
        let app = app(cx);
        cx.update(|cx| {
            app.downloads.update(cx, |downloads, _| {
                downloads.set_loaded(vec![
                    download("a", "downloading"),
                    download("b", "downloading"),
                ])
            });
            apply(
                vec![
                    state("a", "completed"),
                    state("a", "completed"),
                    state("b", "errored"),
                ],
                cx,
            );
            let toasts = app
                .toasts
                .read(cx)
                .iter()
                .map(|t| (t.kind, t.title.to_string()))
                .collect::<Vec<_>>();
            assert_eq!(
                toasts,
                [
                    (ToastKind::Success, "Download Completed".to_string()),
                    (ToastKind::Error, "Download Failed".to_string())
                ]
            );
        });
        assert!(cx.shown_system_notifications().is_empty(), "off by default");
    }

    #[gpui_kit::test]
    fn a_completed_download_notifies_when_both_switches_are_on(cx: &mut TestAppContext) {
        let app = app(cx);
        for (enabled, completion, expected) in [(true, false, 0), (false, true, 0), (true, true, 1)]
        {
            cx.update(|cx| {
                app.settings.update(cx, |settings, _| {
                    settings.values.enable_notifications = enabled;
                    settings.values.download_completion_notification = completion;
                });
                app.downloads
                    .update(cx, |d, _| d.set_loaded(vec![download("a", "downloading")]));
                apply(vec![state("a", "completed")], cx);
            });
            let shown = cx.shown_system_notifications();
            assert_eq!(shown.len(), expected);
            if let Some(shown) = shown.last() {
                assert_eq!(shown.title, "Download Completed");
                assert_eq!(
                    shown.body,
                    "The download for \"Video a\" has completed successfully."
                );
            }
        }
    }

    /// The list is read while the backend is already reporting changes.
    #[gpui_kit::test]
    fn changes_during_loading_are_not_lost(cx: &mut TestAppContext) {
        let app = app(cx);
        cx.update(|cx| {
            apply(
                vec![state("a", "completed"), CoreEvent::Removed("b".into())],
                cx,
            );
            assert!(app.downloads.read(cx).is_loading());
            app.downloads.update(cx, |downloads, _| {
                downloads.set_loaded(vec![download("a", "downloading"), download("b", "paused")])
            });
            let downloads = app.downloads.read(cx);
            assert_eq!(
                downloads.get("a").unwrap().record.download_status,
                "completed"
            );
            assert!(downloads.get("b").is_none());
        });
    }
}

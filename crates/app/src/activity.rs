//! Lets the website count this app among the active users, once a day and unless the user turned
//! that off. Nothing is sent before the user has seen the dialog of the first start, and never under
//! Flatpak.

use crate::lifecycle::{now_ms, save_kv};
use crate::state::AppState;
use gpui_kit::{App, AsyncApp, Task};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use std::time::Duration;

/// How often to look whether a new day has begun. As apps start at different times, they don't all
/// report at midnight.
const CHECK: Duration = Duration::from_secs(60 * 60);

#[derive(Default)]
pub struct Activity {
    /// The day it was counted last since the start, which may not be saved yet.
    last: Option<String>,
    /// The day by this computer's clock on which that was, which can be wrong.
    counted_on: Option<String>,
    checking: Option<Task<()>>,
}

/// The present day in UTC, as the website counts them.
fn today() -> String {
    let now = Timestamp::from_millisecond(now_ms()).unwrap_or_default();
    TimeZone::UTC.to_datetime(now).date().to_string()
}

/// Starts or stops reporting, whenever the settings change.
pub fn follow_settings(cx: &mut App) {
    let app = AppState::get(cx);
    let wanted = !app.environment.flatpak && app.settings.read(cx).allows_telemetry();
    if wanted == app.activity.read(cx).checking.is_some() {
        return;
    }
    app.activity.update(cx, |activity, cx| {
        activity.checking = wanted.then(|| {
            cx.spawn(async move |_, cx| {
                loop {
                    report(cx).await;
                    cx.background_executor().timer(CHECK).await;
                }
            })
        });
    });
}

/// Unless it was counted today already.
async fn report(cx: &mut AsyncApp) {
    let today = today();
    let (app, last, done) = cx.update(|cx| {
        let app = AppState::get(cx);
        let activity = app.activity.read(cx);
        let saved = &app.settings.read(cx).kv.last_counted;
        let last = activity.last.as_ref().or(saved.as_ref()).cloned();
        let done = [&last, &activity.counted_on].contains(&&Some(today.clone()));
        (app.clone(), last, done)
    });
    if done {
        return;
    }
    match app.backend.report_activity(last.as_deref()).await {
        Ok(day) => {
            app.activity.update(cx, |activity, _| {
                activity.last = Some(day.clone());
                activity.counted_on = Some(today);
            });
            if let Err(e) = save_kv(&app, |kv| kv.last_counted = Some(day), cx).await {
                log::error!("Could not remember the last counted day: {e}");
            }
        }
        Err(e) => log::debug!("Could not be counted as an active user: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Loaded;
    use crate::state::Environment;
    use crate::testing::{FakeBackend, accepted};
    use gpui_kit::TestAppContext;
    use neodlp_core::kv::KvPairs;
    use std::rc::Rc;

    fn install(
        environment: Environment,
        kv: KvPairs,
        cx: &mut TestAppContext,
    ) -> (Rc<FakeBackend>, AppState) {
        let backend = FakeBackend::new(Loaded {
            kv: kv.clone(),
            ..Default::default()
        });
        *backend.activity.borrow_mut() = Ok(today());
        let app = cx.update(|cx| AppState::install(backend.clone(), environment, cx));
        app.settings.update(cx, |settings, cx| {
            settings.set_loaded(Default::default(), false, kv);
            cx.notify();
        });
        cx.run_until_parked();
        (backend, app)
    }

    fn reports(backend: &FakeBackend) -> Vec<String> {
        let mut calls = backend.calls();
        calls.retain(|call| call.starts_with("report_activity"));
        calls
    }

    fn wait(cx: &mut TestAppContext) {
        cx.executor().advance_clock(CHECK);
        cx.run_until_parked();
    }

    fn counted(day: &str) -> KvPairs {
        KvPairs {
            last_counted: Some(day.into()),
            ..accepted()
        }
    }

    #[gpui_kit::test]
    fn it_reports_once_a_day(cx: &mut TestAppContext) {
        let (backend, app) = install(Environment::test(), counted("2020-01-01"), cx);
        let first = "report_activity Some(\"2020-01-01\")";
        assert_eq!(reports(&backend), [first]);
        let saved = app
            .settings
            .read_with(cx, |settings, _| settings.kv.last_counted.clone());
        assert_eq!(saved, Some(today()));
        wait(cx);
        wait(cx);
        assert_eq!(reports(&backend).len(), 1);

        // The next day.
        app.activity.update(cx, |activity, _| {
            activity.last = Some("2020-01-02".into());
            activity.counted_on = Some("2020-01-02".into());
        });
        wait(cx);
        wait(cx);
        assert_eq!(
            reports(&backend),
            [first, "report_activity Some(\"2020-01-02\")"]
        );
    }

    #[gpui_kit::test]
    fn another_start_on_the_same_day_asks_nothing(cx: &mut TestAppContext) {
        let (backend, _) = install(Environment::test(), counted(&today()), cx);
        wait(cx);
        assert!(reports(&backend).is_empty());
    }

    #[gpui_kit::test]
    fn a_wrong_clock_does_not_repeat_it(cx: &mut TestAppContext) {
        let (backend, app) = install(Environment::test(), KvPairs::default(), cx);
        *backend.activity.borrow_mut() = Ok("2020-01-01".into());
        accept(&app, cx);
        wait(cx);
        assert_eq!(reports(&backend), ["report_activity None"]);
    }

    fn accept(app: &AppState, cx: &mut TestAppContext) {
        app.settings.update(cx, |settings, cx| {
            settings.accept_disclaimer();
            cx.notify();
        });
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn it_waits_for_the_dialog_and_tries_again_after_a_failure(cx: &mut TestAppContext) {
        let (backend, app) = install(Environment::test(), KvPairs::default(), cx);
        assert!(reports(&backend).is_empty());
        *backend.activity.borrow_mut() = Err("offline".into());
        accept(&app, cx);
        wait(cx);
        assert_eq!(reports(&backend), ["report_activity None"; 2]);
    }

    #[gpui_kit::test]
    fn turning_it_off_stops_it_and_turning_it_on_counts_no_one_twice(cx: &mut TestAppContext) {
        let (backend, app) = install(Environment::test(), KvPairs::default(), cx);
        let turn = |on: bool, cx: &mut TestAppContext| {
            app.settings.update(cx, |settings, cx| {
                settings.values.telemetry_and_sponsored_content = on;
                cx.notify();
            });
            cx.run_until_parked();
        };
        turn(false, cx);
        accept(&app, cx);
        wait(cx);
        assert!(reports(&backend).is_empty());
        turn(true, cx);
        turn(false, cx);
        turn(true, cx);
        assert_eq!(reports(&backend).len(), 1);
    }

    #[gpui_kit::test]
    fn flatpak_is_never_counted(cx: &mut TestAppContext) {
        let flatpak = Environment {
            flatpak: true,
            ..Environment::test()
        };
        let (backend, _) = install(flatpak, accepted(), cx);
        wait(cx);
        assert_eq!(backend.calls(), ["announcements"]);
    }
}

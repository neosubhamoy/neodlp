//! The settings and saving them. A change shows at once and is written in the background, in the
//! order it was made. What can't be saved is taken back.

use crate::state::{AppState, ToastKind};
use gpui_kit::{App, Task};
use neodlp_core::downloader::manager::LogLevel;
use neodlp_core::kv::KvPairs;
use neodlp_core::settings::Settings;
use std::collections::VecDeque;
use std::sync::Arc;

type Change = Arc<dyn Fn(&mut Settings) + Send + Sync>;
type Then = Box<dyn FnOnce(bool, &mut App)>;

enum Step {
    Change(Change, Then),
    Reset,
}

/// What to write next.
enum Batch {
    Changes(Vec<Change>),
    Reset,
}

/// The defaults until the saved ones are loaded.
#[derive(Default)]
pub struct SettingsState {
    /// With the changes that are still being saved.
    pub values: Settings,
    pub uses_defaults: bool,
    pub kv: KvPairs,
    loaded: bool,
    /// Kept apart from `kv`, which another change that was saved before can still replace.
    accepted: bool,
    saved: Settings,
    /// Not saved yet, oldest first.
    steps: VecDeque<Step>,
    saving: bool,
    resets: usize,
}

impl SettingsState {
    pub fn set_loaded(&mut self, values: Settings, uses_defaults: bool, kv: KvPairs) {
        self.saved = values;
        self.uses_defaults = uses_defaults;
        self.kv = kv;
        self.loaded = true;
        self.apply_steps();
    }

    /// Whether the user still has to see the disclaimer.
    pub fn needs_disclaimer(&self) -> bool {
        self.loaded && !self.accepted && !self.kv.disclaimer_accepted
    }

    /// Returns whether that is news, so that it has to be saved.
    pub fn accept_disclaimer(&mut self) -> bool {
        let news = self.needs_disclaimer();
        self.accepted = true;
        news
    }

    /// Whether the app may ask the website for what it shows.
    pub fn may_ask_website(&self) -> bool {
        self.loaded && !self.needs_disclaimer()
    }

    /// Whether sponsored content is shown and the app counts as an active user.
    pub fn allows_telemetry(&self) -> bool {
        self.may_ask_website() && self.values.telemetry_and_sponsored_content
    }

    /// Changes with every reset, which also discards what is typed but not saved.
    pub fn resets(&self) -> usize {
        self.resets
    }

    fn apply_steps(&mut self) {
        let mut values = self.saved.clone();
        for step in &self.steps {
            match step {
                Step::Change(change, _) => change(&mut values),
                Step::Reset => values = Settings::default(),
            }
        }
        self.values = values;
    }

    fn next_batch(&self) -> Option<Batch> {
        let changes: Vec<_> = self
            .steps
            .iter()
            .map_while(|step| match step {
                Step::Change(change, _) => Some(change.clone()),
                Step::Reset => None,
            })
            .collect();
        match self.steps.front()? {
            Step::Reset => Some(Batch::Reset),
            Step::Change(..) => Some(Batch::Changes(changes)),
        }
    }

    /// Takes the first `count` steps off the list and returns what was to follow them.
    fn finish(&mut self, count: usize, saved: Option<Settings>) -> Vec<Then> {
        let done = self.steps.drain(..count);
        let then = done
            .filter_map(|step| match step {
                Step::Change(_, then) => Some(then),
                Step::Reset => None,
            })
            .collect();
        if let Some(saved) = saved {
            self.saved = saved;
        }
        self.apply_steps();
        then
    }
}

pub fn save(change: impl Fn(&mut Settings) + Send + Sync + 'static, cx: &mut App) {
    save_then(change, |_, _| (), cx);
}

/// `then` learns whether the change was saved. A failure is already shown to the user.
pub fn save_then(
    change: impl Fn(&mut Settings) + Send + Sync + 'static,
    then: impl FnOnce(bool, &mut App) + 'static,
    cx: &mut App,
) {
    let settings = AppState::get(cx).settings;
    let mut then = Some(then);
    settings.update(cx, |settings, cx| {
        let before = settings.values.clone();
        change(&mut settings.values);
        if settings.values != before
            && let Some(then) = then.take()
        {
            let step = Step::Change(Arc::new(change), Box::new(then));
            settings.steps.push_back(step);
            cx.notify();
        }
    });
    match then {
        Some(then) => then(true, cx),
        None => write(cx),
    }
}

/// Saves what was typed into a form, which deserves an answer.
pub fn save_and_tell(
    change: impl Fn(&mut Settings) + Send + Sync + 'static,
    title: &'static str,
    description: String,
    cx: &mut App,
) {
    let tell = move |saved, cx: &mut App| {
        if saved {
            AppState::get(cx).toast(ToastKind::Success, title, description, cx);
        }
    };
    save_then(change, tell, cx);
}

/// Puts everything back to its default, including the extension's port.
pub fn reset(cx: &mut App) {
    let settings = AppState::get(cx).settings;
    settings.update(cx, |settings, _| settings.steps.push_back(Step::Reset));
    write(cx);
}

/// Saves the waiting changes, unless that is already happening.
fn write(cx: &mut App) {
    let app = AppState::get(cx);
    if app
        .settings
        .update(cx, |state, _| std::mem::replace(&mut state.saving, true))
    {
        return;
    }
    cx.spawn(async move |cx| {
        loop {
            let batch = app.settings.update(cx, |settings, _| {
                let batch = settings.next_batch();
                settings.saving = batch.is_some();
                batch
            });
            match batch {
                None => break,
                Some(Batch::Changes(changes)) => {
                    let count = changes.len();
                    let change = move |settings: &mut Settings| {
                        changes.iter().for_each(|change| change(settings));
                    };
                    let result = app.backend.update_settings(Box::new(change)).await;
                    cx.update(|cx| changed(&app, count, result, cx));
                }
                Some(Batch::Reset) => {
                    let result = app.backend.reset_settings().await;
                    // Even a failed reset may have changed something.
                    let saved = app.backend.update_settings(Box::new(|_| ())).await;
                    cx.update(|cx| was_reset(&app, result, saved.ok(), cx));
                }
            }
        }
    })
    .detach();
}

fn changed(app: &AppState, count: usize, result: Result<Settings, String>, cx: &mut App) {
    let error = result.as_ref().err().cloned();
    let then = app.settings.update(cx, |settings, cx| {
        settings.uses_defaults &= result.is_err();
        cx.notify();
        settings.finish(count, result.ok())
    });
    let saved = error.is_none();
    if let Some(e) = error {
        failed(app, "Failed to update settings", e, cx);
    }
    then.into_iter().for_each(|then| then(saved, cx));
}

fn was_reset(app: &AppState, result: Result<(), String>, saved: Option<Settings>, cx: &mut App) {
    let folder = app.settings.update(cx, |settings, cx| {
        settings.uses_defaults |= saved.as_ref() == Some(&Settings::default());
        settings.finish(1, saved);
        settings.resets += 1;
        cx.notify();
        settings.values.download_dir.clone()
    });
    app.backend.set_download_dir(&folder);
    match result {
        Ok(()) => app.toast(
            ToastKind::Success,
            "Settings reset successfully",
            "All settings have been reset to default.",
            cx,
        ),
        Err(e) => failed(app, "Failed to reset settings", e, cx),
    }
}

pub fn failed(app: &AppState, title: &'static str, error: String, cx: &mut App) {
    app.log(LogLevel::Error, "NEODLP", format!("{title}: {error}"), cx);
    app.toast(ToastKind::Error, title, error, cx);
}

/// Starts, stops or restarts the PO-token server as the saved settings ask.
pub fn sync_pot(cx: &mut App) -> Task<Result<(), String>> {
    let app = AppState::get(cx);
    let syncing = app.backend.sync_pot();
    cx.spawn(async move |cx| {
        let result = syncing.await;
        if let Err(e) = &result {
            let message = format!("The PO token server is not as the settings ask: {e}");
            cx.update(|cx| app.log(LogLevel::Error, "NEODLP", message, cx));
        }
        result
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Loaded;
    use crate::testing::{FakeBackend, open_window_with, settle};
    use futures::channel::oneshot;
    use gpui_kit::{TestAppContext, VisualTestContext};
    use std::cell::RefCell;
    use std::rc::Rc;

    fn open(
        settings: Settings,
        cx: &mut TestAppContext,
    ) -> (AppState, Rc<FakeBackend>, &mut VisualTestContext) {
        let backend = FakeBackend::new(Loaded {
            settings: settings.clone(),
            ..Default::default()
        });
        let (_, app, backend, cx) = open_window_with(backend, cx);
        cx.update(|_, cx| {
            app.settings.update(cx, |state, _| {
                state.set_loaded(settings, false, crate::testing::accepted())
            })
        });
        (app, backend, cx)
    }

    fn retries(count: u32) -> impl Fn(&mut Settings) + Send + Sync + 'static {
        move |settings| settings.downloads.max_retries = count
    }

    #[gpui_kit::test]
    fn a_change_shows_at_once_and_is_saved(cx: &mut TestAppContext) {
        let (app, backend, cx) = open(Settings::default(), cx);
        let done = Rc::new(RefCell::new(0));
        let count = done.clone();
        cx.update(|_, cx| {
            app.settings
                .update(cx, |state, _| state.uses_defaults = true);
            save_then(
                retries(9),
                move |saved, _| {
                    assert!(saved);
                    *count.borrow_mut() += 1
                },
                cx,
            );
            assert_eq!(app.settings.read(cx).values.downloads.max_retries, 9);
        });
        assert_eq!(*done.borrow(), 0, "not before it is saved");
        settle(cx);
        assert_eq!(
            (backend.saved(), *done.borrow()),
            (vec!["max_retries=9".into()], 1)
        );
        assert!(!cx.update(|_, cx| app.settings.read(cx).uses_defaults));

        cx.update(|_, cx| save(retries(9), cx));
        settle(cx);
        assert_eq!(backend.saved().len(), 1, "nothing changed");
    }

    /// Dragging a slider makes many changes while the first is still being written.
    #[gpui_kit::test]
    fn changes_are_saved_in_order(cx: &mut TestAppContext) {
        let (app, backend, cx) = open(Settings::default(), cx);
        let (release, hold) = oneshot::channel();
        *backend.hold_save.borrow_mut() = Some(hold);
        cx.update(|_, cx| save(retries(6), cx));
        cx.run_until_parked();
        cx.update(|_, cx| {
            save(retries(7), cx);
            save(|settings| settings.quit_on_close = true, cx);
            save(retries(8), cx);
        });
        cx.run_until_parked();
        assert_eq!(backend.saved(), ["max_retries=6"]);
        release.send(()).unwrap();
        settle(cx);
        assert_eq!(
            backend.saved(),
            ["max_retries=6", "max_retries=8 quit_on_close=true"]
        );
        cx.update(|_, cx| {
            let values = &app.settings.read(cx).values;
            assert_eq!(
                (values.downloads.max_retries, values.quit_on_close),
                (8, true)
            );
        });
    }

    #[gpui_kit::test]
    fn what_cannot_be_saved_is_taken_back(cx: &mut TestAppContext) {
        let saved = Settings {
            quit_on_close: true,
            ..Default::default()
        };
        let (app, backend, cx) = open(saved, cx);
        *backend.saving.borrow_mut() = Err("disk full".into());
        cx.update(|_, cx| save_then(retries(9), |saved, _| assert!(!saved), cx));
        settle(cx);
        cx.update(|_, cx| {
            let values = &app.settings.read(cx).values;
            assert_eq!(
                (values.downloads.max_retries, values.quit_on_close),
                (5, true)
            );
            let toasts = app.toasts.read(cx);
            assert_eq!(
                toasts.iter().next().unwrap().title,
                "Failed to update settings"
            );
        });
        *backend.saving.borrow_mut() = Ok(());
        cx.update(|_, cx| save(retries(9), cx));
        settle(cx);
        assert_eq!(
            cx.update(|_, cx| app.settings.read(cx).values.downloads.max_retries),
            9
        );
    }

    #[gpui_kit::test]
    fn a_reset_brings_the_defaults_back(cx: &mut TestAppContext) {
        let saved = Settings {
            download_dir: "/videos".into(),
            ..Default::default()
        };
        let (app, backend, cx) = open(saved, cx);
        cx.update(|_, cx| {
            save(retries(9), cx);
            reset(cx);
        });
        settle(cx);
        cx.update(|_, cx| {
            let state = app.settings.read(cx);
            assert!(state.values == Settings::default() && state.uses_defaults);
            assert_eq!(state.resets(), 1);
            let toasts = app.toasts.read(cx);
            assert_eq!(
                toasts.iter().next().unwrap().title,
                "Settings reset successfully"
            );
        });
        assert!(backend.calls().contains(&"set_download_dir \"\"".into()));
    }

    /// The settings may be gone although the extension's port could not be changed.
    #[gpui_kit::test]
    fn after_a_failed_reset_the_saved_settings_are_shown(cx: &mut TestAppContext) {
        let saved = Settings {
            quit_on_close: true,
            ..Default::default()
        };
        let (app, backend, cx) = open(saved, cx);
        *backend.resetting.borrow_mut() = Err("port in use".into());
        cx.update(|_, cx| reset(cx));
        settle(cx);
        cx.update(|_, cx| {
            assert!(app.settings.read(cx).values == Settings::default());
            let toasts = app.toasts.read(cx);
            assert_eq!(
                toasts.iter().next().unwrap().title,
                "Failed to reset settings"
            );
        });
    }
}

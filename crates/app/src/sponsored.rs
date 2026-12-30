//! What is shown in the places for sponsored content. Nothing is asked for before the user has
//! seen the dialog of the first start, nor while the setting is off, nor
//! under Flatpak.

use crate::lifecycle::now_ms;
use crate::state::AppState;
use gpui_kit::{App, Task};
use neodlp_core::sponsored::{Event, Placement, Slot, pick};
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher as _, Hasher as _, RandomState};
use std::time::Duration;

/// How long the same placements are shown.
const REFRESH: Duration = Duration::from_secs(6 * 60 * 60);
const RETRY: Duration = Duration::from_secs(60 * 60);

#[derive(Default)]
pub struct SponsoredContent {
    chosen: HashMap<Slot, Placement>,
    /// Where the current placement was seen already, so that it counts once.
    counted: HashSet<Slot>,
    refreshing: Option<Task<()>>,
}

impl SponsoredContent {
    pub fn get(&self, slot: Slot) -> Option<&Placement> {
        let placement = self.chosen.get(&slot)?;
        (!placement.is_over(now_ms())).then_some(placement)
    }

    fn choose(&mut self, placements: &[Placement]) {
        let now = now_ms();
        self.chosen = Slot::ALL
            .into_iter()
            .filter_map(|slot| Some((slot, pick(placements, slot, now, random())?.clone())))
            .collect();
        self.counted.clear();
    }
}

fn random() -> u64 {
    RandomState::new().build_hasher().finish()
}

/// Starts or stops showing sponsored content, whenever the settings change.
pub fn follow_settings(cx: &mut App) {
    let app = AppState::get(cx);
    let wanted = !app.environment.flatpak && app.settings.read(cx).allows_telemetry();
    if wanted == app.sponsored.read(cx).refreshing.is_some() {
        return;
    }
    app.sponsored.update(cx, |content, cx| {
        *content = SponsoredContent::default();
        cx.notify();
        if !wanted {
            return;
        }
        content.refreshing = Some(cx.spawn(async move |content, cx| {
            loop {
                let asked = cx.update(|cx| AppState::get(cx).backend.sponsored());
                let wait = match asked.await {
                    Ok(placements) => {
                        let shown = content.update(cx, |content, cx| {
                            content.choose(&placements);
                            cx.notify();
                        });
                        if shown.is_err() {
                            return;
                        }
                        REFRESH
                    }
                    Err(e) => {
                        log::debug!("Could not load sponsored content: {e}");
                        RETRY
                    }
                };
                cx.background_executor().timer(wait).await;
            }
        }));
    });
}

/// To be called whenever the placement is drawn.
pub fn seen(slot: Slot, id: &str, cx: &mut App) {
    let app = AppState::get(cx);
    let first = app
        .sponsored
        .update(cx, |content, _| content.counted.insert(slot));
    if first {
        app.backend.report_sponsored(id, slot, Event::Impression);
    }
}

pub fn open(slot: Slot, placement: &Placement, cx: &mut App) {
    cx.open_url(&placement.url);
    AppState::get(cx)
        .backend
        .report_sponsored(&placement.id, slot, Event::Click);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Loaded;
    use crate::state::Environment;
    use crate::testing::{FakeBackend, accepted};
    use gpui_kit::TestAppContext;
    use neodlp_core::kv::KvPairs;
    use neodlp_core::sponsored::example;
    use std::rc::Rc;

    fn install(cx: &mut TestAppContext) -> (Rc<FakeBackend>, AppState) {
        install_in(Environment::test(), cx)
    }

    fn install_in(
        environment: Environment,
        cx: &mut TestAppContext,
    ) -> (Rc<FakeBackend>, AppState) {
        let backend = FakeBackend::new(Loaded::default());
        *backend.sponsored.borrow_mut() = Ok(vec![example("a", &[Slot::Mcp])]);
        let app = cx.update(|cx| AppState::install(backend.clone(), environment, cx));
        (backend, app)
    }

    /// Without what else the website is asked for.
    fn calls(backend: &FakeBackend) -> Vec<String> {
        let mut calls = backend.calls();
        calls.retain(|call| call.contains("sponsored"));
        calls
    }

    fn load(app: &AppState, kv: KvPairs, cx: &mut TestAppContext) {
        app.settings.update(cx, |settings, cx| {
            settings.set_loaded(Default::default(), false, kv);
            cx.notify();
        });
        cx.run_until_parked();
    }

    fn turn(app: &AppState, on: bool, cx: &mut TestAppContext) {
        app.settings.update(cx, |settings, cx| {
            settings.values.telemetry_and_sponsored_content = on;
            cx.notify();
        });
        cx.run_until_parked();
    }

    fn shown(app: &AppState, cx: &mut TestAppContext) -> Option<String> {
        app.sponsored.read_with(cx, |content, _| {
            content.get(Slot::Mcp).map(|it| it.id.clone())
        })
    }

    #[gpui_kit::test]
    fn nothing_is_asked_for_before_the_disclaimer_is_accepted(cx: &mut TestAppContext) {
        let (backend, app) = install(cx);
        turn(&app, true, cx);
        load(&app, KvPairs::default(), cx);
        assert!(calls(&backend).is_empty());
        app.settings.update(cx, |settings, cx| {
            assert!(settings.accept_disclaimer());
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(calls(&backend), ["sponsored"]);
        assert_eq!(shown(&app, cx).as_deref(), Some("a"));
    }

    #[gpui_kit::test]
    fn turning_it_off_hides_it_and_stops_asking(cx: &mut TestAppContext) {
        let (backend, app) = install(cx);
        load(&app, accepted(), cx);
        turn(&app, false, cx);
        assert_eq!(shown(&app, cx), None);
        cx.executor().advance_clock(REFRESH * 3);
        cx.run_until_parked();
        assert_eq!(calls(&backend), ["sponsored"]);
        turn(&app, true, cx);
        assert_eq!(calls(&backend).len(), 2);
        assert_eq!(shown(&app, cx).as_deref(), Some("a"));
    }

    #[gpui_kit::test]
    fn flatpak_never_has_any(cx: &mut TestAppContext) {
        let flatpak = Environment {
            flatpak: true,
            ..Environment::test()
        };
        let (backend, app) = install_in(flatpak, cx);
        load(&app, accepted(), cx);
        turn(&app, true, cx);
        assert!(calls(&backend).is_empty());
        assert_eq!(shown(&app, cx), None);
    }

    #[gpui_kit::test]
    fn it_is_refreshed_and_kept_while_that_fails(cx: &mut TestAppContext) {
        let (backend, app) = install(cx);
        load(&app, accepted(), cx);
        *backend.sponsored.borrow_mut() = Err("offline".into());
        cx.executor().advance_clock(REFRESH);
        cx.run_until_parked();
        assert_eq!(calls(&backend).len(), 2);
        assert_eq!(shown(&app, cx).as_deref(), Some("a"));

        *backend.sponsored.borrow_mut() = Ok(vec![example("b", &[Slot::Mcp])]);
        cx.executor().advance_clock(RETRY);
        cx.run_until_parked();
        assert_eq!(shown(&app, cx).as_deref(), Some("b"));
    }

    #[gpui_kit::test]
    fn each_placement_counts_once_until_the_next_refresh(cx: &mut TestAppContext) {
        let (backend, app) = install(cx);
        load(&app, accepted(), cx);
        cx.update(|cx| {
            seen(Slot::Mcp, "a", cx);
            seen(Slot::Mcp, "a", cx);
        });
        cx.executor().advance_clock(REFRESH);
        cx.run_until_parked();
        cx.update(|cx| seen(Slot::Mcp, "a", cx));
        let counted = "report_sponsored a Mcp Impression";
        assert_eq!(
            calls(&backend),
            ["sponsored", counted, "sponsored", counted]
        );
    }
}

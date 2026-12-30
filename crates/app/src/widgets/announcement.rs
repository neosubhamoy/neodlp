//! The latest announcement as an alert that can be closed. See `announcements.rs` of the app.

use crate::announcements;
use crate::ui::alert::{Alert, AlertVariant};
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::theme::UiTheme;
use gpui_icons::LucideIcon;
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, div};
use neodlp_core::announcements::Level;

pub fn latest(cx: &App) -> Option<Div> {
    let announcement = announcements::latest(cx)?;
    let theme = UiTheme::read(cx);
    let id = announcement.id;
    let alert = Alert::new("announcement")
        .variant(match announcement.level {
            Level::Info => AlertVariant::Info,
            Level::Success => AlertVariant::Success,
            Level::Warning => AlertVariant::Warning,
        })
        .title(announcement.title)
        .description(announcement.message)
        .children(announcement.url.map(|url| {
            Button::new("announcement-link")
                .variant(ButtonVariant::Outline)
                .size(ButtonSize::Sm)
                .label("Learn More")
                .on_click(move |_, _, cx| cx.open_url(&url))
        }))
        // Room for the button that closes it.
        .pr(theme.space(12.));
    Some(
        div().relative().w_full().child(alert).child(
            div()
                .absolute()
                .top(theme.space(1.5))
                .right(theme.space(1.5))
                .child(
                    Button::new("announcement-close")
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::IconSm)
                        .aria_label("Close Announcement")
                        .icon(LucideIcon::X)
                        .on_click(move |_, _, cx| announcements::close(id.clone(), cx)),
                ),
        ),
    )
}

#[cfg(test)]
mod tests {
    use crate::backend::Loaded;
    use crate::state::AppState;
    use crate::testing::{FakeBackend, accepted, click, open_window_with, settle, video};
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{TestAppContext, VisualTestContext};
    use neodlp_core::announcements::{Announcement, example};
    use neodlp_core::kv::KvPairs;
    use neodlp_core::settings::Settings;
    use neodlp_core::sponsored::{self, Slot};
    use std::rc::Rc;

    fn open(
        announcements: Vec<Announcement>,
        kv: KvPairs,
        cx: &mut TestAppContext,
    ) -> (AppState, Rc<FakeBackend>, &mut VisualTestContext) {
        let backend = FakeBackend::new(Loaded {
            kv: kv.clone(),
            ..Default::default()
        });
        *backend.announcements.borrow_mut() = Ok(announcements);
        *backend.sponsored.borrow_mut() = Ok(vec![sponsored::example("s", &[Slot::Downloader])]);
        let (_, app, backend, cx) = open_window_with(backend, cx);
        cx.update(|_, cx| {
            app.settings.update(cx, |settings, cx| {
                let values = Settings {
                    telemetry_and_sponsored_content: true,
                    ..Default::default()
                };
                settings.set_loaded(values, false, kv);
                cx.notify();
            })
        });
        settle(cx);
        (app, backend, cx)
    }

    fn has(id: &'static str, cx: &mut VisualTestContext) -> bool {
        cx.update(|window, _| window.try_find(id).is_some())
    }

    fn title(cx: &mut VisualTestContext) -> Option<String> {
        cx.update(|window, _| {
            let alert = window.try_find("announcement")?;
            Some(alert.label()?.to_string())
        })
    }

    #[gpui_kit::test]
    fn it_is_between_the_search_and_the_banner(cx: &mut TestAppContext) {
        let (app, backend, cx) = open(vec![example("a", None)], accepted(), cx);
        cx.update(|window, _| {
            let news = window.find("announcement").bounds();
            let banner = window.find("sponsored-downloader").bounds();
            assert!(news.bottom() < banner.top() && banner.bottom() <= gpui_kit::px(680.));
        });
        click("announcement-link", cx);
        assert_eq!(cx.opened_url().as_deref(), Some("https://example.com/a"));
        *backend.metadata.borrow_mut() = Ok(video());
        cx.update(|_, cx| {
            app.downloader.update(cx, |downloader, cx| {
                downloader.request("https://example.com/v", cx)
            })
        });
        settle(cx);
        assert!(!has("announcement", cx));
    }

    #[gpui_kit::test]
    fn closing_it_is_remembered_and_shows_the_one_before(cx: &mut TestAppContext) {
        let over = example("over", Some(1));
        let all = vec![over, example("new", None), example("old", None)];
        let (_, backend, cx) = open(all, accepted(), cx);
        assert_eq!(title(cx).as_deref(), Some("Title new"));
        click("announcement-close", cx);
        assert_eq!(title(cx).as_deref(), Some("Title old"));
        let saved = r#"update_kv closed=["new"]"#.to_string();
        assert!(backend.calls().contains(&saved), "{:?}", backend.calls());
    }

    #[gpui_kit::test]
    fn a_closed_one_stays_closed_after_a_restart(cx: &mut TestAppContext) {
        let mut kv = accepted();
        kv.close_announcement("a");
        let (_, _, cx) = open(vec![example("a", None)], kv, cx);
        assert!(!has("announcement", cx));
    }

    #[gpui_kit::test]
    fn nothing_is_asked_for_before_the_disclaimer_is_accepted(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(vec![example("a", None)], KvPairs::default(), cx);
        assert!(!backend.calls().contains(&"announcements".into()));
        click("welcome-accept", cx);
        assert!(has("announcement", cx));
    }
}

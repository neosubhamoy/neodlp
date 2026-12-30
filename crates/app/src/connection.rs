//! Notices when the computer loses its network, which the window then says above every page.

use crate::state::AppState;
use crate::ui::alert::{Alert, AlertVariant};
use crate::ui::theme::UiTheme;
use gpui_icons::LucideIcon;
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, div};
use std::time::Duration;

const CHECK: Duration = Duration::from_secs(5);
/// Changing from one network to another isn't worth a word.
const CHECK_AGAIN: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct Connection {
    lost: bool,
}

/// Looks regularly, as long as the app runs.
pub fn watch(cx: &mut App) {
    cx.spawn(async move |cx| {
        let app = cx.update(|cx| AppState::get(cx));
        loop {
            let mut lost = !app.backend.is_connected().await;
            if lost
                && !app
                    .connection
                    .read_with(cx, |connection, _| connection.lost)
            {
                cx.background_executor().timer(CHECK_AGAIN).await;
                lost = !app.backend.is_connected().await;
            }
            app.connection.update(cx, |connection, cx| {
                if connection.lost != lost {
                    connection.lost = lost;
                    cx.notify();
                }
            });
            cx.background_executor().timer(CHECK).await;
        }
    })
    .detach();
}

/// Says that there is no network, if so.
pub fn notice(cx: &App) -> Option<Div> {
    if !AppState::get(cx).connection.read(cx).lost {
        return None;
    }
    let theme = UiTheme::read(cx);
    let alert = Alert::new("no-connection")
        .variant(AlertVariant::Warning)
        .icon(LucideIcon::WifiOff)
        .title("No Network Connection")
        .description(
            "NeoDLP will not function properly without a network. Please check your connection.",
        );
    Some(
        div()
            .flex_none()
            .px(theme.space(4.))
            .pt(theme.space(4.))
            .child(alert),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Loaded;
    use crate::state::Page;
    use crate::testing::{FakeBackend, open_window_with, settle};
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{TestAppContext, VisualTestContext};

    fn wait(time: Duration, cx: &mut VisualTestContext) {
        cx.executor().advance_clock(time);
        settle(cx);
    }

    fn is_shown(cx: &mut VisualTestContext) -> bool {
        cx.update(|window, _| window.try_find("no-connection").is_some())
    }

    #[gpui_kit::test]
    fn it_is_said_on_every_page_until_the_network_is_back(cx: &mut TestAppContext) {
        let (_, app, backend, cx) = open_window_with(FakeBackend::new(Loaded::default()), cx);
        cx.update(|_, cx| watch(cx));
        settle(cx);
        assert!(!is_shown(cx));

        backend.connected.set(false);
        wait(CHECK, cx);
        wait(CHECK_AGAIN, cx);
        for page in [Page::Downloader, Page::Queue, Page::Library, Page::Settings] {
            cx.update(|_, cx| app.go_to(page, cx));
            settle(cx);
            assert!(is_shown(cx), "{page:?}");
        }

        backend.connected.set(true);
        wait(CHECK, cx);
        assert!(!is_shown(cx));
    }

    #[gpui_kit::test]
    fn a_short_interruption_is_not_mentioned(cx: &mut TestAppContext) {
        let (_, _, backend, cx) = open_window_with(FakeBackend::new(Loaded::default()), cx);
        backend.connected.set(false);
        cx.update(|_, cx| watch(cx));
        cx.run_until_parked();
        assert!(!is_shown(cx));
        backend.connected.set(true);
        wait(CHECK_AGAIN, cx);
        assert!(!is_shown(cx));
    }
}

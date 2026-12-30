//! Shown at the first start, until the user confirms it: what the app may be used for, and the
//! choice about telemetry and sponsored content.

use crate::lifecycle::save_kv;
use crate::settings::save;
use crate::state::AppState;
use crate::ui::alert_dialog::{alert_dialog_action, alert_dialog_with};
use crate::ui::dialog::{
    DialogHandle, dialog_description, dialog_header, dialog_popup, dialog_title,
};
use crate::ui::label::label_for;
use crate::ui::switch::Switch;
use crate::ui::theme::{UiTheme, primitives::text};
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Div, Subscription, TestSupportExt as _, Window, div};
use std::rc::Rc;

/// Also in the README and on the Info tab of the settings.
pub const DISCLAIMER: &str = "NeoDLP facilitates downloading from various Online Platforms with \
    different Policies and Terms of Use which Users must follow. We strictly do not promote any \
    unauthorized downloading of copyrighted content. NeoDLP is only made for downloading content \
    that the user holds the copyright to or has the authority for. Users must use the downloaded \
    content wisely and solely at their own legal responsibility. The developer is not responsible \
    for any action taken by the user, and takes zero direct or indirect liability for that matter.";

const SWITCH: &str = "welcome-telemetry";
const TELEMETRY: &str = "Telemetry and Sponsored Content";

pub struct WelcomeDialog {
    dialog: DialogHandle,
    _subscription: Subscription,
}

fn is_due(cx: &App) -> bool {
    AppState::get(cx).settings.read(cx).needs_disclaimer()
}

impl WelcomeDialog {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = AppState::get(cx).settings;
        Self {
            dialog: DialogHandle::new(is_due(cx)),
            _subscription: cx.observe_in(&settings, window, |this, _, window, cx| {
                if is_due(cx) && !this.dialog.is_open() {
                    this.dialog.open(window, cx);
                }
                cx.notify();
            }),
        }
    }
}

fn accept(cx: &mut App) {
    let app = AppState::get(cx);
    let news = app.settings.update(cx, |settings, cx| {
        cx.notify();
        settings.accept_disclaimer()
    });
    if !news {
        return;
    }
    cx.spawn(async move |cx| {
        if let Err(e) = save_kv(&app, |kv| kv.disclaimer_accepted = true, cx).await {
            log::error!("Could not remember that the disclaimer was accepted: {e}");
        }
    })
    .detach();
}

impl Render for WelcomeDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        alert_dialog_with("welcome-dialog", &self.dialog, popup, window, cx)
            // Escape would cancel it.
            .on_cancel(|_, _, _| false)
            .on_ok(|_, _, cx| {
                accept(cx);
                true
            })
    }
}

/// The switch is on the right, in the middle of the text's height.
fn telemetry(cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let on = AppState::get(cx)
        .settings
        .read(cx)
        .values
        .telemetry_and_sponsored_content;
    let set = |on: &bool, _: &mut Window, cx: &mut App| {
        let on = *on;
        save(move |s| s.telemetry_and_sponsored_content = on, cx);
    };
    div()
        .flex()
        .items_center()
        .gap(theme.space(4.))
        .px(theme.space(4.))
        .py(theme.space(3.))
        .rounded(theme.radius.lg)
        .border_1()
        .border_color(theme.colors.border)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(theme.space(1.5))
                .child(label_for(SWITCH, TELEMETRY, on, false, Rc::new(set), cx))
                .child(
                    text::xs(div(), theme)
                        .text_color(theme.colors.muted_foreground)
                        .child(
                            "Helps to keep NeoDLP free. Only views, clicks and active users are \
                             counted, nothing about you. You can change this anytime in the \
                             settings.",
                        ),
                ),
        )
        .child(
            div().flex_none().child(
                Switch::new(SWITCH)
                    .aria_label(TELEMETRY)
                    .checked(on)
                    .on_change(set),
            ),
        )
}

fn popup(_: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let theme = UiTheme::read(cx).clone();
    let muted = theme.colors.muted_foreground;
    let icon = div()
        .flex_none()
        .size(theme.space(10.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.radius.lg)
        .bg(theme.colors.primary.opacity(0.1))
        .child(
            lucide(LucideIcon::TriangleAlert)
                .size(theme.space(5.))
                .text_color(theme.colors.primary),
        );
    let header = dialog_header(cx)
        .flex_row()
        .items_center()
        .gap(theme.space(3.))
        .child(icon)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(dialog_title("welcome-title", cx).child("Before You Start"))
                .child(
                    text::sm(div(), &theme)
                        .text_color(muted)
                        .child("Please read this before using NeoDLP"),
                ),
        );
    // Under Flatpak there is neither.
    let telemetry = (!AppState::get(cx).environment.flatpak).then(|| telemetry(cx));
    dialog_popup("welcome-popup", "Before You Start", cx)
        .test_support()
        .max_w(theme.space(128.))
        .gap(theme.space(4.))
        .child(header)
        .child(
            dialog_description("welcome-description", cx)
                .p(theme.space(4.))
                .rounded(theme.radius.lg)
                .bg(theme.colors.muted.opacity(0.5))
                .child(DISCLAIMER),
        )
        .children(telemetry)
        .child(
            alert_dialog_action("welcome-accept")
                .w_full()
                .child("I Understood"),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Loaded;
    use crate::state::Environment;
    use crate::testing::{FakeBackend, accepted, click, open_window_in, settle};
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{TestAppContext, VisualTestContext};
    use neodlp_core::kv::KvPairs;
    use neodlp_core::settings::Settings;

    fn open(
        kv: KvPairs,
        cx: &mut TestAppContext,
    ) -> (AppState, Rc<FakeBackend>, &mut VisualTestContext) {
        open_in(Environment::test(), kv, cx)
    }

    fn open_in(
        environment: Environment,
        kv: KvPairs,
        cx: &mut TestAppContext,
    ) -> (AppState, Rc<FakeBackend>, &mut VisualTestContext) {
        let backend = FakeBackend::new(Loaded::default());
        let (_, app, backend, cx) = open_window_in(environment, backend, cx);
        assert!(!is_open(cx), "nothing is known yet");
        cx.update(|_, cx| {
            app.settings.update(cx, |settings, cx| {
                settings.set_loaded(Settings::default(), true, kv);
                cx.notify();
            })
        });
        settle(cx);
        (app, backend, cx)
    }

    fn is_open(cx: &mut VisualTestContext) -> bool {
        cx.update(|window, _| window.try_find("welcome-popup").is_some())
    }

    #[gpui_kit::test]
    fn it_stays_until_it_is_understood(cx: &mut TestAppContext) {
        let (app, backend, cx) = open(KvPairs::default(), cx);
        assert!(is_open(cx));
        cx.simulate_keystrokes("escape");
        settle(cx);
        cx.simulate_click(
            gpui_kit::point(gpui_kit::px(5.), gpui_kit::px(5.)),
            Default::default(),
        );
        settle(cx);
        assert!(is_open(cx));
        assert!(backend.calls().is_empty());

        click("welcome-accept", cx);
        assert!(!is_open(cx));
        let calls = backend.calls();
        assert!(calls.contains(&"update_kv disclaimer".into()), "{calls:?}");
        assert!(calls.contains(&"sponsored".into()));
        cx.update(|_, cx| assert!(app.settings.read(cx).kv.disclaimer_accepted));
    }

    #[gpui_kit::test]
    fn it_is_shown_only_once(cx: &mut TestAppContext) {
        let (_, _, cx) = open(accepted(), cx);
        assert!(!is_open(cx));
    }

    #[gpui_kit::test]
    fn its_switch_is_the_setting(cx: &mut TestAppContext) {
        let (app, backend, cx) = open(KvPairs::default(), cx);
        click(SWITCH, cx);
        assert_eq!(backend.saved(), ["telemetry_and_sponsored_content=false"]);
        click("welcome-accept", cx);
        let calls = backend.calls();
        assert!(!calls.contains(&"sponsored".into()), "{calls:?}");
        assert!(!calls.iter().any(|it| it.starts_with("report_activity")));
        cx.update(|_, cx| {
            assert!(!app.settings.read(cx).values.telemetry_and_sponsored_content);
        });
    }

    #[gpui_kit::test]
    fn flatpak_has_only_the_disclaimer(cx: &mut TestAppContext) {
        let environment = Environment {
            flatpak: true,
            ..Environment::test()
        };
        let (_, backend, cx) = open_in(environment, KvPairs::default(), cx);
        assert!(is_open(cx));
        cx.update(|window, _| {
            assert!(window.try_find(SWITCH).is_none());
        });
        click("welcome-accept", cx);
        assert!(!is_open(cx));
        let calls = backend.calls();
        assert!(calls.contains(&"announcements".into()), "{calls:?}");
        assert!(!calls.contains(&"sponsored".into()));
    }
}

//! Offers a new version of the app and shows how installing it goes.

use super::REPOSITORY;
use crate::lifecycle::{self, UPDATE_ADVICE};
use crate::state::AppState;
use crate::ui::alert_dialog::alert_dialog_with;
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::card::{card, card_description, card_title};
use crate::ui::dialog::{DialogHandle, dialog_description, dialog_popup, dialog_title};
use crate::ui::progress::Progress;
use crate::ui::spinner::Spinner;
use crate::ui::theme::UiTheme;
use crate::ui::tooltip::{AnchoredTooltip as _, text_tooltip};
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::base::Placement;
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Div, FontWeight, Subscription, TestSupportExt as _, Window, div};
use neodlp_core::tools::ytdlp::Platform;

/// For the collapsed sidebar.
pub fn update_hint(cx: &App) -> impl IntoElement {
    let theme = UiTheme::read(cx);
    div()
        .id("update-hint")
        .test_support()
        .relative()
        .size(theme.space(8.))
        .flex()
        .items_center()
        .justify_center()
        .child(
            lucide(LucideIcon::CircleArrowUp)
                .size(theme.space(4.))
                .text_color(theme.colors.primary),
        )
        .anchored_tooltip_at(Placement::Right, |_, cx| {
            let text = "Update Available\n(Expand sidebar to view update)";
            text_tooltip(text.into(), cx)
        })
}

/// On Linux the package manager installs new versions, so there it only leads to the release.
pub fn update_card(version: &str, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let app = AppState::get(cx);
    let by_hand = app.environment.platform == Platform::Linux;
    let busy = app.tools.read(cx).installing.is_some() || app.downloads.read(cx).ongoing() > 0;
    let release = format!("{REPOSITORY}/releases/tag/v{version}");
    let changelog = release.clone();
    card(cx)
        .gap(theme.space(4.))
        .p(theme.space(4.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(theme.space(1.))
                .child(
                    card_title(cx)
                        .text_size(theme.text(14.))
                        .line_height(theme.text(20.))
                        .child(format!("Update Available (v{version})")),
                )
                .child(card_description(cx).child(UPDATE_ADVICE))
                .child(
                    div()
                        .id("read-changelog")
                        .test_support()
                        .mt(theme.space(1.))
                        .text_size(theme.text(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .cursor_pointer()
                        .on_click(move |_, _, cx| cx.open_url(&changelog))
                        .child("✨ Read Changelog"),
                ),
        )
        .child(
            Button::new(if by_hand {
                "download-update"
            } else {
                "install-update"
            })
            .variant(ButtonVariant::Default)
            .size(ButtonSize::Sm)
            .w_full()
            .disabled(busy)
            .label(if by_hand {
                "Download Now"
            } else {
                "Update Now"
            })
            .on_click(move |_, _, cx| {
                if by_hand {
                    cx.open_url(&release);
                } else {
                    lifecycle::install_app_update(cx).detach();
                }
            }),
        )
}

/// Open while an update is being installed. It can't be closed: the app is about to end.
pub struct UpdateDialog {
    dialog: DialogHandle,
    _subscription: Subscription,
}

impl UpdateDialog {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let tools = AppState::get(cx).tools;
        let installing = tools.read(cx).installing.is_some();
        let subscription = cx.observe_in(&tools, window, |this, tools, window, cx| {
            if tools.read(cx).installing.is_some() {
                this.dialog.open(window, cx);
            } else {
                this.dialog.close(window, cx);
            }
            cx.notify();
        });
        Self {
            dialog: DialogHandle::new(installing),
            _subscription: subscription,
        }
    }
}

impl Render for UpdateDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        alert_dialog_with(
            "update-dialog",
            &self.dialog,
            |_, cx| progress(cx),
            window,
            cx,
        )
        .on_cancel(|_, _, _| false)
        .on_ok(|_, _, _| false)
    }
}

fn progress(cx: &App) -> impl IntoElement + use<> {
    let theme = UiTheme::read(cx);
    let app = AppState::get(cx);
    let tools = app.tools.read(cx);
    let version = tools.app_update.clone().unwrap_or_default();
    let percent = tools.installing.unwrap_or_default();
    let step = if percent < 100. {
        format!("Downloading... {percent}%")
    } else {
        "Installing...".to_owned()
    };
    dialog_popup("update-popup", "Updating NeoDLP", cx)
        .test_support()
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(theme.space(1.5))
                .text_center()
                .child(
                    div()
                        .size(theme.space(16.))
                        .mb(theme.space(2.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(theme.radius.md)
                        .bg(theme.colors.muted)
                        .child(
                            lucide(LucideIcon::CircleArrowUp)
                                .size(theme.space(8.))
                                .text_color(theme.colors.primary),
                        ),
                )
                .child(dialog_title("update-title", cx).child("Updating NeoDLP"))
                .child(dialog_description("update-description", cx).child(format!(
                    "Updating NeoDLP to v{version}. Please be patient and do not quit the app \
                     until the update finishes. It will restart by itself to complete the \
                     update. Please allow all system prompts from NeoDLP if asked."
                ))),
        )
        .child(
            Progress::new("update-progress")
                .label("Update progress")
                .value(percent),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .gap(theme.space(2.))
                .text_size(theme.text(14.))
                .child(Spinner::new("updating").color(theme.colors.foreground))
                .child(
                    div()
                        .id("update-step")
                        .test_support()
                        .aria_label(step.clone())
                        .child(step),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Loaded;
    use crate::testing::{FakeBackend, download, open_window_on, settle};
    use futures::channel::oneshot;
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{TestAppContext, VisualTestContext};
    use std::rc::Rc;

    fn open(cx: &mut TestAppContext) -> (AppState, Rc<FakeBackend>, &mut VisualTestContext) {
        let backend = FakeBackend::new(Loaded::default());
        let (_, app, backend, cx) = open_window_on(Platform::Windows, backend, cx);
        cx.update(|_, cx| {
            app.tools.update(cx, |tools, cx| {
                tools.app_update = Some("9.0.0".into());
                cx.notify();
            });
        });
        settle(cx);
        (app, backend, cx)
    }

    #[gpui_kit::test]
    fn an_update_is_installed_from_inside_the_app(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        let (release, hold) = oneshot::channel();
        backend.hold_install.replace(Some(hold));
        *backend.installing.borrow_mut() = Err("no space".into());
        cx.update(|window, _| assert!(window.try_find("update-popup").is_none()));
        cx.update(|window, cx| window.click("install-update", cx));
        settle(cx);
        cx.update(|window, _| {
            window.find_by_label("Downloading... 0%");
        });
        let progress = backend.install_progress.take().unwrap();
        progress.unbounded_send(42.04).unwrap();
        settle(cx);
        cx.simulate_keystrokes("escape");
        cx.simulate_keystrokes("enter");
        settle(cx);
        cx.update(|window, _| {
            window.find_by_label("Downloading... 42%");
        });
        progress.unbounded_send(100.).unwrap();
        settle(cx);
        cx.update(|window, _| {
            window.find_by_label("Installing...");
        });
        release.send(()).unwrap();
        settle(cx);
        cx.update(|window, _| assert!(window.try_find("update-popup").is_none(), "it failed"));
    }

    #[gpui_kit::test]
    fn updating_waits_for_the_downloads(cx: &mut TestAppContext) {
        let (app, backend, cx) = open(cx);
        cx.update(|_, cx| {
            app.downloads.update(cx, |downloads, cx| {
                downloads.set_loaded(vec![download("a", "downloading")]);
                cx.notify();
            });
        });
        settle(cx);
        cx.update(|window, cx| window.click("install-update", cx));
        settle(cx);
        assert!(!backend.calls().contains(&"install_app_update".to_string()));
        cx.update(|window, _| assert!(window.try_find("update-popup").is_none()));
    }
}

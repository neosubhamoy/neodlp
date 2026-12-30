//! Asks whether to download what was chosen in the browser. Everything is known already, so
//! nothing is searched.

use crate::images::ImageSize;
use crate::pages::downloader::state::Found;
use crate::state::{AppState, Page, ToastKind};
use crate::ui::alert_dialog::{alert_dialog_action, alert_dialog_cancel, alert_dialog_with};
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::dialog::{
    DialogHandle, dialog_description, dialog_footer, dialog_header, dialog_popup, dialog_title,
};
use crate::ui::theme::{UiTheme, primitives::text};
use crate::widgets::choice_card::creator;
use crate::widgets::thumbnail::Thumbnail;
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Subscription, TestSupportExt as _, Window, div};
use neodlp_core::detect::Detected;
use neodlp_core::logic::format;
use neodlp_core::logic::selection::{Choices, Selection, Summary};
use serde_json::Value;
use std::rc::Rc;
use std::sync::Arc;

struct Chosen {
    found: Found,
    json: Arc<Value>,
    selection: Selection,
}

/// Waits here until the window is there to show it.
#[derive(Default)]
pub struct ChosenVideo(Option<Chosen>);

impl ChosenVideo {
    pub fn is_open(&self) -> bool {
        self.0.is_some()
    }

    /// `false` if the video has no such format.
    pub fn offer(&mut self, detected: Detected, format: &str, cx: &mut Context<Self>) -> bool {
        let choices = Choices::new(&detected.media, &[]);
        if choices.find(format).is_none() {
            return false;
        }
        let mut selection = Selection::default();
        selection.choose_format(format);
        self.0 = Some(Chosen {
            found: Found {
                media: Rc::new(detected.media),
                choices: Rc::new(choices),
            },
            json: detected.json,
            selection,
        });
        cx.notify();
        true
    }

    fn take(&mut self, cx: &mut Context<Self>) -> Option<Chosen> {
        cx.notify();
        self.0.take()
    }

    fn summary(&self, cx: &App) -> Option<Summary> {
        let Chosen {
            found, selection, ..
        } = self.0.as_ref()?;
        let settings = AppState::get(cx).settings;
        let settings = &settings.read(cx).values.downloads;
        Some(Summary::new(
            &found.media,
            &found.choices,
            selection,
            settings,
        ))
    }
}

fn close(cx: &mut App) -> Option<Chosen> {
    let chosen = AppState::get(cx).chosen;
    chosen.update(cx, |chosen, cx| chosen.take(cx))
}

/// Returns whether it can be downloaded as it is.
fn download(cx: &mut App) -> bool {
    let app = AppState::get(cx);
    let Some(summary) = app.chosen.read(cx).summary(cx) else {
        return true;
    };
    if !summary.can_start {
        return false;
    }
    let Some(chosen) = close(cx) else { return true };
    let mut params = summary.start_params(&chosen.found.media, &chosen.selection);
    params.metadata = Some(chosen.json);
    let answer = app.backend.start_download(params);
    cx.spawn(async move |cx| {
        let answer = answer.await;
        cx.update(|cx| {
            let app = AppState::get(cx);
            if let Err(e) = answer {
                log::error!("Could not start the download: {e}");
                let text = "There was an error initiating the download.";
                app.toast(ToastKind::Error, "Failed to Start Download", text, cx);
            } else {
                app.show_queue_after_start(cx);
            }
        });
    })
    .detach();
    true
}

/// Goes on in the downloader, where subtitles and the like can be chosen too.
fn more_options(cx: &mut App) {
    let Some(chosen) = close(cx) else { return };
    AppState::get(cx).downloader.update(cx, |downloader, cx| {
        downloader.show(chosen.found, chosen.selection, cx)
    });
    AppState::get(cx).go_to(Page::Downloader, cx);
}

pub struct ChosenDialog {
    dialog: DialogHandle,
    _subscriptions: [Subscription; 2],
}

/// The disclaimer of the first start goes first.
fn is_due(cx: &App) -> bool {
    let app = AppState::get(cx);
    app.chosen.read(cx).is_open() && !app.settings.read(cx).needs_disclaimer()
}

impl ChosenDialog {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let app = AppState::get(cx);
        Self {
            dialog: DialogHandle::new(is_due(cx)),
            _subscriptions: [
                cx.observe_in(&app.chosen, window, |this, _, window, cx| {
                    this.follow(window, cx)
                }),
                cx.observe_in(&app.settings, window, |this, _, window, cx| {
                    this.follow(window, cx)
                }),
            ],
        }
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = is_due(cx);
        if open && !self.dialog.is_open() {
            self.dialog.open(window, cx);
        } else if !open && self.dialog.is_open() {
            self.dialog.close(window, cx);
        }
        cx.notify();
    }
}

impl Render for ChosenDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        alert_dialog_with("chosen-dialog", &self.dialog, popup, window, cx)
            .on_cancel(|_, _, cx| {
                close(cx);
                true
            })
            .on_ok(|_, _, cx| download(cx))
    }
}

fn popup(_: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let theme = UiTheme::read(cx).clone();
    let popup = dialog_popup("chosen-popup", "Download from Browser", cx)
        .test_support()
        .max_w(theme.space(128.));
    let state = AppState::get(cx).chosen;
    let state = state.read(cx);
    let (Some(chosen), Some(summary)) = (&state.0, state.summary(cx)) else {
        return popup;
    };
    let video = &chosen.found.media;
    let small = || text::xs(div(), &theme).text_color(theme.colors.muted_foreground);
    let duration = video.duration_string.as_deref().filter(|d| !d.is_empty());
    let creator = Some(creator(video))
        .filter(|name| *name != "unknown")
        .map(|name| small().truncate().child(name.to_owned()));
    let format = chosen.found.choices.find(&chosen.selection.format);
    let name = format.map(|format| format.title()).unwrap_or_default();
    let details = div()
        .flex()
        .gap(theme.space(3.))
        .child(
            div().flex_none().w(theme.space(40.)).child(
                Thumbnail::new(
                    "chosen-thumbnail",
                    video.thumbnail.clone(),
                    ImageSize::Small,
                )
                .radius(theme.radius.lg),
            ),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(theme.space(1.))
                .child(
                    text::sm(div(), &theme)
                        .line_clamp(2)
                        .child(summary.title.clone()),
                )
                .children(creator)
                .children(duration.map(|duration| {
                    small()
                        .flex()
                        .items_center()
                        .gap(theme.space(2.))
                        .child(
                            lucide(LucideIcon::Clock)
                                .size(theme.space(4.))
                                .text_color(theme.colors.muted_foreground),
                        )
                        .child(format::duration_string(duration))
                })),
        );
    let quality = div()
        .id("chosen-quality")
        .test_support()
        .aria_label(summary.text.clone())
        .px(theme.space(3.))
        .py(theme.space(2.))
        .rounded(theme.radius.lg)
        .border_1()
        .border_color(theme.colors.border)
        .child(text::sm(div(), &theme).child(name))
        .child(small().child(summary.text.clone()));
    let note = (!summary.can_start).then(|| {
        small()
            .id("chosen-note")
            .test_support()
            .child("Custom commands are turned on. Choose one under More Options.")
    });
    popup
        .child(
            dialog_header(cx)
                .child(dialog_title("chosen-title", cx).child("Download from Browser"))
                .child(
                    dialog_description("chosen-description", cx)
                        .child("Check your choice and start the download."),
                ),
        )
        .child(details)
        .child(quality)
        .children(note)
        .child(
            dialog_footer(cx)
                .child(alert_dialog_cancel("chosen-cancel").child("Cancel"))
                .child(
                    Button::new("chosen-more")
                        .variant(ButtonVariant::Outline)
                        .label("More Options")
                        .on_click(|_, _, cx| more_options(cx)),
                )
                .child(
                    alert_dialog_action("chosen-download")
                        .disabled(!summary.can_start)
                        .child("Download"),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Loaded;
    use crate::testing::{FakeBackend, click, open_window_with, settle, toasts, video};
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{TestAppContext, VisualTestContext};
    use neodlp_core::logic::selection::BEST;

    fn open<'a>(
        format: &str,
        cx: &'a mut TestAppContext,
    ) -> (AppState, Rc<FakeBackend>, &'a mut VisualTestContext) {
        let (_, app, backend, cx) = open_window_with(FakeBackend::new(Loaded::default()), cx);
        choose(&app, format, cx);
        (app, backend, cx)
    }

    fn choose(app: &AppState, format: &str, cx: &mut VisualTestContext) {
        let detected = Detected {
            id: "found".into(),
            media: video(),
            json: Arc::new(serde_json::json!({ "raw": true })),
        };
        cx.update(|_, cx| {
            app.chosen
                .update(cx, |chosen, cx| assert!(chosen.offer(detected, format, cx)));
        });
        settle(cx);
    }

    fn is_shown(cx: &mut VisualTestContext) -> bool {
        cx.update(|window, _| window.try_find("chosen-popup").is_some())
    }

    #[gpui_kit::test]
    fn the_chosen_quality_is_downloaded_without_a_search(cx: &mut TestAppContext) {
        let (app, backend, cx) = open("137", cx);
        assert!(is_shown(cx));
        cx.update(|window, _| {
            window.find_by_label("Auto - MP4 (1920x1080) • 3.81 MB");
        });
        click("chosen-download", cx);
        assert!(!is_shown(cx));
        let started = backend.started.borrow();
        assert_eq!(started.len(), 1);
        assert_eq!(started[0].selected_format, "137");
        assert_eq!(started[0].url, "https://www.youtube.com/watch?v=abc");
        assert_eq!(started[0].metadata.as_ref().unwrap()["raw"], true);
        assert!(!backend.calls().iter().any(|call| call.starts_with("fetch")));
        cx.update(|_, cx| assert_eq!(*app.page.read(cx), Page::Queue));
    }

    #[gpui_kit::test]
    fn the_page_stays_if_the_queue_is_not_wanted(cx: &mut TestAppContext) {
        let (app, backend, cx) = open(BEST, cx);
        cx.update(|_, cx| crate::settings::save(|s| s.open_queue_on_start = false, cx));
        click("chosen-download", cx);
        assert_eq!(backend.started.borrow().len(), 1);
        cx.update(|_, cx| assert_eq!(*app.page.read(cx), Page::Downloader));
    }

    #[gpui_kit::test]
    fn cancelling_downloads_nothing(cx: &mut TestAppContext) {
        let (app, backend, cx) = open(BEST, cx);
        click("chosen-cancel", cx);
        assert!(!is_shown(cx));
        choose(&app, "140", cx);
        assert!(is_shown(cx), "another one can be chosen");
        cx.simulate_keystrokes("escape");
        settle(cx);
        assert!(!is_shown(cx));
        assert!(backend.started.borrow().is_empty());
    }

    #[gpui_kit::test]
    fn it_opens_whatever_is_in_the_url_field(cx: &mut TestAppContext) {
        let (_, app, backend, cx) = open_window_with(FakeBackend::new(Loaded::default()), cx);
        for url in ["nonsense", ""] {
            app.downloader
                .update(cx, |downloader, cx| downloader.set_url(url, cx));
            settle(cx);
            cx.update(|window, _| {
                window.find("url-error");
            });
            choose(&app, "137", cx);
            assert!(is_shown(cx), "{url:?}");
            click("chosen-cancel", cx);
        }
        assert!(!backend.calls().iter().any(|call| call.starts_with("fetch")));
    }

    #[gpui_kit::test]
    fn more_options_are_in_the_downloader(cx: &mut TestAppContext) {
        let (app, backend, cx) = open("140", cx);
        click("chosen-more", cx);
        assert!(!is_shown(cx));
        cx.update(|window, cx| {
            assert_eq!(*app.page.read(cx), Page::Downloader);
            let downloader = app.downloader.read(cx);
            assert_eq!(downloader.selection().format, "140");
            assert_eq!(downloader.url(), "https://www.youtube.com/watch?v=abc");
            window.find("format-140");
        });
        assert!(!backend.calls().iter().any(|call| call.starts_with("fetch")));
    }

    #[gpui_kit::test]
    fn a_custom_command_has_to_be_chosen_first(cx: &mut TestAppContext) {
        let (app, backend, cx) = open("140", cx);
        cx.update(|window, cx| {
            app.settings.update(cx, |state, _| {
                state.values.downloads.use_custom_commands = true
            });
            window.refresh();
        });
        settle(cx);
        cx.update(|window, _| {
            window.find("chosen-note");
        });
        cx.simulate_keystrokes("enter");
        settle(cx);
        assert!(is_shown(cx));
        assert!(backend.started.borrow().is_empty());
    }

    #[gpui_kit::test]
    fn a_failure_is_reported(cx: &mut TestAppContext) {
        let (app, backend, cx) = open("140", cx);
        *backend.starting.borrow_mut() = Err("no space".into());
        click("chosen-download", cx);
        assert_eq!(toasts(&app, cx), ["Failed to Start Download"]);
    }
}

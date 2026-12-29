//! Choosing the part of a video to download.

use super::preview::Preview;
use super::state::Downloader;
use crate::state::AppState;
use crate::ui::dialog::{
    DialogHandle, dialog_close, dialog_description, dialog_header, dialog_popup, dialog_title,
    dialog_with,
};
use crate::ui::label::{OnChange, label_for};
use crate::ui::slider::Slider;
use crate::ui::switch::Switch;
use crate::ui::theme::{UiTheme, primitives::text};
use crate::widgets::number_input::{Changed, NumberInput};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Div, Entity, FontWeight, KeyDownEvent, Subscription, Window, div};
use neodlp_core::logic::format;
use neodlp_core::logic::media::Media;
use neodlp_core::logic::selection::Trim;
use std::rc::Rc;

pub struct Trimmer {
    dialog: DialogHandle,
    downloader: Entity<Downloader>,
    start: Entity<NumberInput>,
    end: Entity<NumberInput>,
    preview: Entity<Preview>,
    _subscriptions: [Subscription; 3],
}

impl Trimmer {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let downloader = AppState::get(cx).downloader;
        let start = cx.new(|cx| NumberInput::new("Trim Start", 0., window, cx));
        let end = cx.new(|cx| NumberInput::new("Trim End", 0., window, cx));
        let subscriptions = [
            cx.observe_in(&downloader, window, |this, _, window, cx| {
                this.sync(window, cx)
            }),
            cx.subscribe(&start, |this, _, Changed(start), cx| {
                if let Some(trim) = this.trim(cx) {
                    this.set(start.floor(), trim.end, cx);
                }
            }),
            cx.subscribe(&end, |this, _, Changed(end), cx| {
                if let Some(trim) = this.trim(cx) {
                    this.set(trim.start, end.floor(), cx);
                }
            }),
        ];
        let mut this = Self {
            dialog: DialogHandle::new(false),
            downloader,
            start,
            end,
            preview: cx.new(|cx| Preview::new(window, cx)),
            _subscriptions: subscriptions,
        };
        this.sync(window, cx);
        this
    }

    pub fn dialog(&self) -> &DialogHandle {
        &self.dialog
    }

    fn trim(&self, cx: &App) -> Option<Trim> {
        let state = self.downloader.read(cx);
        Trim::new(&state.found()?.media, state.selection())
    }

    /// Shows the selection's values in the number fields.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(trim) = self.trim(cx) {
            self.start.update(cx, |input, cx| {
                input.set_range(0., trim.end - 1., cx);
                input.set_value(trim.start, window, cx);
            });
            self.end.update(cx, |input, cx| {
                input.set_range(trim.start + 1., trim.duration, cx);
                input.set_value(trim.end, window, cx);
            });
        }
        let media = video(self.downloader.read(cx)).cloned();
        self.preview
            .update(cx, |preview, cx| preview.show(media, window, cx));
        cx.notify();
    }

    /// The player gets the keys that aren't typed into a field.
    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let typing = [&self.start, &self.end]
            .iter()
            .any(|input| input.read(cx).is_typing(window, cx));
        if !typing {
            self.preview
                .update(cx, |preview, cx| preview.key(event, window, cx));
        }
    }

    fn set(&self, start: f64, end: f64, cx: &mut Context<Self>) {
        self.downloader.update(cx, |downloader, cx| {
            downloader.select(
                |selection| selection.config.trim_stamps = Some(vec![start, end]),
                cx,
            )
        });
    }
}

fn precise_cuts(on: bool, set: OnChange, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let (id, name) = ("precise-cuts", "Precise Cuts");
    let toggle = set.clone();
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(theme.space(4.))
        .child(
            div()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(theme.space(1.))
                .child(label_for(id, name, on, false, toggle, cx))
                .child(
                    text::xs(div(), theme)
                        .text_color(theme.colors.muted_foreground)
                        .child(
                            "Cut exactly at the chosen times instead of up to some seconds \
                             earlier. Much slower, as that part is re-encoded.",
                        ),
                ),
        )
        .child(
            Switch::new(id)
                .aria_label(name)
                .checked(on)
                .on_change(move |on, window, cx| set(on, window, cx)),
        )
}

/// The video that is trimmed.
fn video(state: &Downloader) -> Option<&Media> {
    let media = &state.found()?.media;
    match state.selection().playlist_items.as_slice() {
        [position] if !media.entries.is_empty() => media.entry(*position),
        _ => Some(media),
    }
}

impl Render for Trimmer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let trim = self.trim(cx);
        if !self.dialog.is_open() {
            // However it was closed, nobody sees or hears it any more.
            self.preview
                .update(cx, |preview, cx| preview.stop(window, cx));
        }
        let preview = self.preview.clone();
        let (start, end) = (self.start.clone(), self.end.clone());
        let space = cx.listener(|this, event: &KeyDownEvent, window, cx| {
            // Before a button that was clicked last takes it for another click.
            if event.keystroke.key == "space" {
                this.key(event, window, cx);
            }
        });
        // The slider for the trimmed part keeps its arrows.
        let others = cx.listener(Self::key);
        let slide =
            cx.listener(|this, values: &[f64; 2], _, cx| this.set(values[0], values[1], cx));
        let precise = self.downloader.read(cx).selection().config.precise_cuts;
        let downloader = self.downloader.clone();
        let set_precise: OnChange = Rc::new(move |on, _, cx| {
            let on = *on;
            downloader.update(cx, |downloader, cx| {
                downloader.select(|selection| selection.config.precise_cuts = on, cx)
            })
        });
        let dialog = dialog_with(
            "trimmer",
            &self.dialog,
            |_, cx| {
                let theme = UiTheme::read(cx).clone();
                let small = || text::xs(div(), &theme).font_weight(FontWeight::MEDIUM);
                let content = trim.map(|trim| {
                    let times = div()
                        .flex()
                        .justify_between()
                        .child(small().child("00:00"))
                        .child(
                            small()
                                .text_color(theme.colors.muted_foreground)
                                .child(trim.label()),
                        )
                        .child(small().child(format::duration(trim.duration)));
                    let slider = Slider::new("trim-stamps")
                        .aria_label("Trimmed part")
                        .range(0., trim.duration)
                        .step(1.)
                        .min_gap(1.)
                        .values(vec![trim.start, trim.end])
                        .on_change(move |values, window, cx| {
                            if let Ok(values) = values.try_into() {
                                slide(values, window, cx);
                            }
                        });
                    div()
                        .flex()
                        .flex_col()
                        .gap(theme.space(3.))
                        .child(preview)
                        .child(
                            div()
                                .mt(theme.space(1.))
                                .flex()
                                .items_center()
                                .gap(theme.space(4.))
                                .child(div().flex_1().child(start))
                                .child(div().text_color(theme.colors.muted_foreground).child("—"))
                                .child(div().flex_1().child(end)),
                        )
                        .child(times)
                        .child(div().py(theme.space(1.)).child(slider))
                        .child(precise_cuts(precise, set_precise, cx))
                });
                dialog_popup("trimmer-popup", "Trimmer", cx)
                    .child(
                        dialog_header(cx)
                            .child(dialog_title("trimmer-title", cx).child("Trimmer"))
                            .child(
                                dialog_description("trimmer-description", cx)
                                    .child("Partially download selected media segment"),
                            ),
                    )
                    .children(content)
                    .child(dialog_close("trimmer-close", cx))
            },
            window,
            cx,
        );
        div()
            .capture_key_down(space)
            .on_key_down(others)
            .child(dialog)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{open_found, settle, video};
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{TestAppContext, VisualTestContext};

    fn stamps(app: &AppState, cx: &mut VisualTestContext) -> Option<Vec<f64>> {
        cx.update(|_, cx| {
            let config = &app.downloader.read(cx).selection().config;
            config.trim_stamps.clone()
        })
    }

    #[gpui_kit::test]
    fn cuts_are_only_precise_on_request(cx: &mut TestAppContext) {
        let (app, _, cx) = open_found(video(), cx);
        cx.update(|window, cx| window.click("open-trimmer", cx));
        settle(cx);
        let precise = |cx: &mut VisualTestContext| {
            cx.update(|_, cx| app.downloader.read(cx).selection().config.precise_cuts)
        };
        assert!(!precise(cx));
        for (click, expected) in [("precise-cuts", true), ("precise-cuts-label", false)] {
            cx.update(|window, cx| window.click(click, cx));
            settle(cx);
            assert_eq!(precise(cx), expected);
        }
    }

    #[gpui_kit::test]
    fn both_ends_can_be_moved(cx: &mut TestAppContext) {
        let (app, _, cx) = open_found(video(), cx);
        cx.update(|window, cx| window.click("open-trimmer", cx));
        settle(cx);
        assert_eq!(stamps(&app, cx), None);
        let trimmer = cx.update(|window, cx| cx.new(|cx| Trimmer::new(window, cx)));
        let (start, end) = trimmer.read_with(cx, |this, _| (this.start.clone(), this.end.clone()));
        let values = |cx: &mut VisualTestContext| {
            settle(cx);
            (
                start.read_with(cx, |input, _| input.value()),
                end.read_with(cx, |input, _| input.value()),
            )
        };
        assert_eq!(values(cx), (0., 100.), "whole seconds");
        start.update(cx, |_, cx| cx.emit(Changed(20.)));
        assert_eq!(stamps(&app, cx), Some(vec![20., 100.]));
        assert_eq!(values(cx), (20., 100.));
        end.update(cx, |_, cx| cx.emit(Changed(30.)));
        assert_eq!(stamps(&app, cx), Some(vec![20., 30.]));

        // Another format starts over.
        cx.update(|_, cx| {
            app.downloader.update(cx, |downloader, cx| {
                downloader.select(|selection| selection.choose_format("140"), cx)
            })
        });
        assert_eq!(values(cx), (0., 100.));
    }
}

//! Choosing the part of a video to download.

use super::state::Downloader;
use crate::images::ImageSize;
use crate::state::AppState;
use crate::ui::dialog::{
    DialogHandle, dialog_close, dialog_description, dialog_header, dialog_popup, dialog_title,
    dialog_with,
};
use crate::ui::slider::Slider;
use crate::ui::theme::{UiTheme, primitives::text};
use crate::widgets::number_input::{Changed, NumberInput};
use crate::widgets::thumbnail::Thumbnail;
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Div, Entity, FontWeight, Subscription, Window, div};
use neodlp_core::logic::format;
use neodlp_core::logic::media::Media;
use neodlp_core::logic::selection::Trim;

pub struct Trimmer {
    dialog: DialogHandle,
    downloader: Entity<Downloader>,
    start: Entity<NumberInput>,
    end: Entity<NumberInput>,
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
        cx.notify();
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
        let media = video(self.downloader.read(cx));
        let thumbnail = media
            .filter(|media| media.is_youtube())
            .map(|media| media.thumbnail.clone());
        let (start, end) = (self.start.clone(), self.end.clone());
        let slide =
            cx.listener(|this, values: &[f64; 2], _, cx| this.set(values[0], values[1], cx));
        dialog_with(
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
                        .child(match thumbnail {
                            // The preview will play here.
                            Some(url) => Thumbnail::new("trim-preview", url, ImageSize::Full)
                                .radius(theme.radius.lg)
                                .into_any_element(),
                            None => no_preview(cx).into_any_element(),
                        })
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
        )
    }
}

fn no_preview(cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let muted = theme.colors.muted_foreground;
    div()
        .w_full()
        .aspect_ratio(16. / 9.)
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(theme.space(2.))
        .rounded(theme.radius.md)
        .border_2()
        .border_dashed()
        .border_color(theme.colors.primary.opacity(0.5))
        .bg(theme.colors.background)
        .child(
            lucide(LucideIcon::EyeOff)
                .size(theme.space(6.))
                .text_color(theme.colors.primary),
        )
        .child(
            text::sm(div(), theme)
                .font_weight(FontWeight::MEDIUM)
                .text_color(muted)
                .child("Preview Unavailable"),
        )
        .child(
            text::xs(div(), theme)
                .text_color(muted)
                .child("Currently, only YouTube videos can be previewed."),
        )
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

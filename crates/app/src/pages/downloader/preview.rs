//! Watching a video before downloading it.

use crate::images::ImageSize;
use crate::state::AppState;
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::slider::Slider;
use crate::ui::spinner::Spinner;
use crate::ui::theme::{UiTheme, primitives::text};
use crate::widgets::thumbnail::Thumbnail;
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Div, FocusHandle, FontWeight, RenderImage, Task, TestSupportExt as _,
    Window, black, div, img,
};
use image::{Frame, RgbaImage};
use neodlp_core::logic::format;
use neodlp_core::logic::media::Media;
use neodlp_core::preview::player::{Picture, Player, PreviewError, Status};
use std::sync::Arc;

#[derive(Default)]
enum Stage {
    /// Only the thumbnail; playing starts with a click.
    #[default]
    Idle,
    Opening,
    Playing {
        player: Box<dyn Player>,
        status: Status,
    },
    Failed(String),
    /// Previews don't work on this computer.
    Unavailable,
}

pub struct Preview {
    media: Option<Media>,
    stage: Stage,
    /// What the video shows right now.
    picture: Option<Arc<RenderImage>>,
    volume: f64,
    muted: bool,
    hovered: bool,
    controls: FocusHandle,
    /// Opens the player and follows it.
    following: Option<Task<()>>,
}

impl Preview {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.on_release(|this, cx| this.forget_picture(cx)).detach();
        Self {
            media: None,
            stage: Stage::Idle,
            picture: None,
            volume: 1.,
            muted: false,
            hovered: false,
            controls: cx.focus_handle(),
            following: None,
        }
    }

    /// Another video ends the one that is playing.
    pub fn show(&mut self, media: Option<Media>, cx: &mut Context<Self>) {
        if self.media != media {
            self.stop(cx);
            self.media = media;
            cx.notify();
        }
    }

    pub fn stop(&mut self, cx: &mut Context<Self>) {
        if matches!(self.stage, Stage::Idle) {
            return;
        }
        self.stage = Stage::Idle;
        self.following = None;
        self.hovered = false;
        self.forget_picture(cx);
        cx.notify();
    }

    /// GPUI keeps its own copy until told otherwise.
    fn forget_picture(&mut self, cx: &mut App) {
        if let Some(picture) = self.picture.take() {
            cx.drop_image(picture, None);
        }
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        let Some(media) = self.media.clone() else {
            return;
        };
        self.stage = Stage::Opening;
        self.forget_picture(cx);
        self.following = Some(cx.spawn(async move |this, cx| {
            // The streams the search found may not work any more, so new ones get a chance.
            for fresh in [false, true] {
                let backend = cx.update(|cx| AppState::get(cx).backend);
                let player = match backend.preview(&media, fresh).await {
                    Ok(player) => player,
                    Err(e) => {
                        let _ = this.update(cx, |this, cx| this.fail(e, cx));
                        return;
                    }
                };
                let feed = player.feed();
                if this.update(cx, |this, cx| this.play(player, cx)).is_err() {
                    return;
                }
                loop {
                    let (picture, status) = feed.next().await;
                    let error = status.error.clone();
                    let shown = this.update(cx, |this, cx| {
                        this.follow(picture, status, cx);
                        this.picture.is_some()
                    });
                    match (error, shown) {
                        (_, Err(_)) => return,
                        (None, _) => {}
                        (Some(_), Ok(false)) if !fresh => break,
                        (Some(e), _) => {
                            let _ = this.update(cx, |this, cx| this.fail(e.into(), cx));
                            return;
                        }
                    }
                }
            }
        }));
        cx.notify();
    }

    fn fail(&mut self, error: PreviewError, cx: &mut Context<Self>) {
        self.stage = match error {
            PreviewError::NoLibrary(e) => {
                log::warn!("There are no previews: {e}");
                Stage::Unavailable
            }
            PreviewError::Other(e) => Stage::Failed(e),
        };
        self.forget_picture(cx);
        cx.notify();
    }

    fn play(&mut self, player: Box<dyn Player>, cx: &mut Context<Self>) {
        player.set_volume(self.loudness());
        let status = Status {
            loading: true,
            ..Default::default()
        };
        self.stage = Stage::Playing { player, status };
        cx.notify();
    }

    fn follow(&mut self, picture: Option<Picture>, new: Status, cx: &mut Context<Self>) {
        let Stage::Playing { status, .. } = &mut self.stage else {
            return;
        };
        *status = new;
        let image = picture
            .and_then(|picture| RgbaImage::from_raw(picture.width, picture.height, picture.pixels));
        if let Some(image) = image {
            self.forget_picture(cx);
            self.picture = Some(Arc::new(RenderImage::new(vec![Frame::new(image)])));
        }
        cx.notify();
    }

    fn toggle(&mut self, cx: &mut Context<Self>) {
        match &mut self.stage {
            Stage::Playing { player, status } => {
                let play = status.paused || status.ended;
                if status.ended {
                    player.seek(0.);
                }
                player.set_paused(!play);
            }
            Stage::Opening => {}
            _ => self.open(cx),
        }
    }

    fn seek(&mut self, time: f64, cx: &mut Context<Self>) {
        if let Stage::Playing { player, status } = &mut self.stage {
            player.seek(time);
            // The handle stays under the pointer.
            status.time = time;
            cx.notify();
        }
    }

    fn loudness(&self) -> f64 {
        if self.muted { 0. } else { self.volume }
    }

    fn set_volume(&mut self, volume: f64, muted: bool, cx: &mut Context<Self>) {
        (self.volume, self.muted) = (volume, muted);
        if let Stage::Playing { player, .. } = &self.stage {
            player.set_volume(self.loudness());
        }
        cx.notify();
    }

    /// The bar with the buttons.
    fn controls(&self, status: &Status, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = UiTheme::read(cx).clone();
        let button = |id: &'static str, icon, label: &'static str| {
            Button::new(id)
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::IconXs)
                .icon(icon)
                .aria_label(label)
        };
        let (icon, label) = if status.ended {
            (LucideIcon::RotateCcw, "Replay")
        } else if status.paused {
            (LucideIcon::Play, "Play")
        } else {
            (LucideIcon::Pause, "Pause")
        };
        let loudness = self.loudness();
        let (volume_icon, volume_label) = if loudness == 0. {
            (LucideIcon::VolumeX, "Unmute")
        } else {
            (LucideIcon::Volume2, "Mute")
        };
        let time = |time: f64| {
            text::xs(div(), &theme)
                .flex_none()
                .font_weight(FontWeight::MEDIUM)
                .child(format::duration(time.floor()))
        };
        div()
            .id("preview-controls")
            .test_support()
            .track_focus(&self.controls)
            .absolute()
            .left(theme.space(2.))
            .right(theme.space(2.))
            .bottom(theme.space(2.))
            .px(theme.space(2.))
            .py(theme.space(1.))
            .flex()
            .items_center()
            .gap(theme.space(2.))
            .rounded(theme.radius.md)
            .bg(theme.colors.background.opacity(0.85))
            .text_color(theme.colors.foreground)
            // Clicks beside the buttons don't reach the picture.
            .occlude()
            .child(
                button("preview-toggle", icon, label)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle(cx))),
            )
            .child(time(status.time))
            .child(
                div().flex_1().child(
                    Slider::new("preview-time")
                        .aria_label("Position")
                        .range(0., status.duration.max(1.))
                        .step(1.)
                        .value(status.time)
                        .disabled(status.duration <= 0.)
                        .on_change(cx.listener(|this, values: &[f64], _, cx| {
                            this.seek(values[0], cx);
                        })),
                ),
            )
            .child(time(status.duration))
            .child(
                button("preview-mute", volume_icon, volume_label).on_click(cx.listener(
                    |this, _, _, cx| {
                        let silent = this.loudness() == 0.;
                        // Unmuting has to be heard.
                        let volume = if this.volume == 0. { 1. } else { this.volume };
                        this.set_volume(volume, !silent, cx);
                    },
                )),
            )
            .child(
                div().w(theme.space(14.)).flex_none().child(
                    Slider::new("preview-volume")
                        .aria_label("Volume")
                        .step(5.)
                        .value(loudness * 100.)
                        .on_change(cx.listener(|this, values: &[f64], _, cx| {
                            this.set_volume(values[0] / 100., false, cx);
                        })),
                ),
            )
    }
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let Some(media) = self.media.as_ref().filter(|media| media.is_youtube()) else {
            return no_preview("Currently, only YouTube videos can be previewed.", cx)
                .into_any_element();
        };
        let radius = theme.radius.lg;
        let background = match &self.picture {
            Some(picture) => img(picture.clone())
                .absolute()
                .size_full()
                .rounded(radius)
                .id("preview-picture")
                .test_support()
                .into_any_element(),
            None => Thumbnail::new("trim-preview", media.thumbnail.clone(), ImageSize::Full)
                .radius(radius)
                .into_any_element(),
        };
        let centered = |child: AnyElement| {
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(child)
        };
        let spinner = || {
            let spinner = Spinner::new("preview-spinner").color(theme.colors.foreground);
            let disc = div()
                .id("preview-loading")
                .p(theme.space(3.))
                .rounded_full()
                .bg(theme.colors.background.opacity(0.85))
                .child(spinner);
            centered(disc.test_support().into_any_element())
        };
        let (overlay, controls) = match &self.stage {
            Stage::Unavailable => {
                let reason = "Previews need mpv's library (libmpv), which was not found.";
                return no_preview(reason, cx).into_any_element();
            }
            Stage::Idle => {
                let play = Button::new("preview-play")
                    .variant(ButtonVariant::Secondary)
                    .size(ButtonSize::IconLg)
                    .icon(LucideIcon::Play)
                    .aria_label("Play")
                    .rounded_full()
                    .on_click(cx.listener(|this, _, _, cx| this.open(cx)));
                (Some(centered(play.into_any_element())), None)
            }
            Stage::Opening => (Some(spinner()), None),
            Stage::Failed(error) => {
                let retry = Button::new("preview-retry")
                    .size(ButtonSize::Sm)
                    .label("Try Again")
                    .on_click(cx.listener(|this, _, _, cx| this.open(cx)));
                let message = div()
                    .size_full()
                    .p(theme.space(6.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(theme.space(2.))
                    .rounded(radius)
                    .bg(theme.colors.background.opacity(0.85))
                    .child(
                        text::sm(div(), &theme)
                            .font_weight(FontWeight::MEDIUM)
                            .child("Something went wrong."),
                    )
                    .child(
                        text::xs(div(), &theme)
                            .text_center()
                            .text_color(theme.colors.muted_foreground)
                            .line_clamp(3)
                            .child(error.clone()),
                    )
                    .child(retry);
                (Some(centered(message.into_any_element())), None)
            }
            Stage::Playing { status, .. } => {
                let used = self.hovered || self.controls.contains_focused(window, cx);
                let controls = (used || status.paused || status.ended)
                    .then(|| self.controls(&status.clone(), cx));
                (status.loading.then(spinner), controls)
            }
        };
        let playing = matches!(self.stage, Stage::Playing { .. });
        div()
            .id("preview")
            .test_support()
            .relative()
            .w_full()
            .aspect_ratio(16. / 9.)
            .rounded(radius)
            .when(self.picture.is_some(), |frame| frame.bg(black()))
            .on_hover(cx.listener(|this, hovered, _, cx| {
                this.hovered = *hovered;
                cx.notify();
            }))
            .when(playing, |frame| {
                frame.on_click(cx.listener(|this, _, _, cx| this.toggle(cx)))
            })
            .child(background)
            .children(overlay)
            .children(controls)
            .into_any_element()
    }
}

fn no_preview(reason: &'static str, cx: &App) -> Div {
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
        .child(text::xs(div(), theme).text_color(muted).child(reason))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeBackend, click, open_found, settle, video};
    use futures::channel::oneshot;
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{ElementId, TestAppContext, VisualTestContext, point, px};
    use std::rc::Rc;

    fn open(cx: &mut TestAppContext) -> (AppState, Rc<FakeBackend>, &mut VisualTestContext) {
        let (app, backend, cx) = open_found(video(), cx);
        click("open-trimmer", cx);
        (app, backend, cx)
    }

    fn there(id: impl Into<ElementId>, cx: &mut VisualTestContext) -> bool {
        let id = id.into();
        cx.update(|window, _| window.try_find(id).is_some())
    }

    fn told(backend: &FakeBackend) -> Vec<String> {
        std::mem::take(&mut *backend.played.lock().unwrap())
    }

    fn asked(backend: &FakeBackend) -> Vec<String> {
        let calls = backend.calls().into_iter();
        calls.filter(|call| call.starts_with("preview")).collect()
    }

    /// What the latest player says.
    fn say(backend: &FakeBackend, cx: &mut VisualTestContext, change: impl FnOnce(&mut Status)) {
        let feed = backend.feeds.borrow().last().unwrap().clone();
        feed.update(change);
        settle(cx);
    }

    fn show_picture(backend: &FakeBackend, cx: &mut VisualTestContext) {
        let feed = backend.feeds.borrow().last().unwrap().clone();
        feed.show(Picture {
            width: 16,
            height: 9,
            pixels: vec![255; 16 * 9 * 4],
        });
        settle(cx);
    }

    #[gpui_kit::test]
    fn it_plays_after_a_click_and_stops_with_the_dialog(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        assert!(there("trim-preview", cx) && asked(&backend).is_empty());
        let (release, hold) = oneshot::channel();
        *backend.hold_preview.borrow_mut() = Some(hold);
        click("preview-play", cx);
        assert!(there("preview-loading", cx) && !there("preview-play", cx));
        release.send(()).unwrap();
        settle(cx);
        assert_eq!(asked(&backend), ["preview abc fresh=false"]);
        assert_eq!(told(&backend), ["volume=1"]);
        assert!(there("preview-loading", cx) && !there("preview-picture", cx));

        show_picture(&backend, cx);
        say(&backend, cx, |status| status.duration = 100.);
        assert!(there("preview-picture", cx) && !there("trim-preview", cx));
        assert!(!there("preview-loading", cx));

        click("trimmer-close", cx);
        assert_eq!(told(&backend), ["stopped"]);
        click("open-trimmer", cx);
        assert!(there("preview-play", cx) && !there("preview-picture", cx));
    }

    #[gpui_kit::test]
    fn what_is_on_the_picture_is_centered(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        let off = |id: &'static str, cx: &mut VisualTestContext| {
            cx.update(|window, _| {
                let frame = window.find("preview").bounds().center();
                let distance = window.find(id).bounds().center() - frame;
                distance.x.abs().max(distance.y.abs())
            })
        };
        assert!(off("preview-play", cx) < px(2.));
        click("preview-play", cx);
        assert!(off("preview-loading", cx) < px(2.));
        show_picture(&backend, cx);
        assert!(off("preview-picture", cx) < px(2.));
    }

    #[gpui_kit::test]
    fn a_player_that_comes_too_late_is_stopped(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        let (release, hold) = oneshot::channel();
        *backend.hold_preview.borrow_mut() = Some(hold);
        click("preview-play", cx);
        click("trimmer-close", cx);
        let _ = release.send(());
        settle(cx);
        assert_eq!(told(&backend), ["stopped"]);
    }

    #[gpui_kit::test]
    fn another_search_or_a_closed_window_stops_it(cx: &mut TestAppContext) {
        let (app, backend, cx) = open(cx);
        click("preview-play", cx);
        told(&backend);
        backend.metadata.borrow_mut().as_mut().unwrap().id = Some("other".into());
        cx.update(|_, cx| {
            app.downloader
                .update(cx, |downloader, cx| downloader.request("https://b", cx))
        });
        settle(cx);
        assert_eq!(told(&backend), ["stopped"]);

        click("preview-play", cx);
        assert_eq!(told(&backend), ["volume=1"]);
        cx.update(|window, _| window.remove_window());
        cx.run_until_parked();
        assert_eq!(told(&backend), ["stopped"]);
    }

    #[gpui_kit::test]
    fn the_controls_drive_the_player(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        click("preview-play", cx);
        show_picture(&backend, cx);
        let paused = |status: &mut Status| {
            (status.duration, status.time, status.paused) = (100., 10., true);
        };
        say(&backend, cx, paused);
        told(&backend);

        click("preview-toggle", cx);
        assert_eq!(told(&backend), ["paused=false"]);
        say(&backend, cx, |status| status.paused = false);
        click("preview-toggle", cx);
        assert_eq!(told(&backend), ["paused=true"]);

        let position = cx.update(|window, _| window.find("preview-time").bounds());
        cx.simulate_click(position.center(), Default::default());
        settle(cx);
        assert_eq!(told(&backend), ["seek 50"], "and it isn't paused by that");

        click("preview-mute", cx);
        click("preview-mute", cx);
        assert_eq!(told(&backend), ["volume=0", "volume=1"]);
        let volume = cx.update(|window, _| window.find("preview-volume").bounds());
        cx.simulate_click(volume.center(), Default::default());
        settle(cx);
        assert_eq!(told(&backend), ["volume=0.5"]);

        // The volume is kept for the next video, and the end starts over.
        say(&backend, cx, |status| status.ended = true);
        cx.update(|window, _| {
            window.find_by_label("Replay");
        });
        click("preview-toggle", cx);
        assert_eq!(told(&backend), ["seek 0", "paused=false"]);
        click("trimmer-close", cx);
        click("open-trimmer", cx);
        click("preview-play", cx);
        assert_eq!(told(&backend), ["stopped", "volume=0.5"]);
    }

    #[gpui_kit::test]
    fn the_controls_hide_while_it_plays(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        click("preview-play", cx);
        show_picture(&backend, cx);
        let frame = cx.update(|window, _| window.find("preview").bounds());
        let outside = frame.origin - point(px(5.), px(5.));
        cx.simulate_mouse_move(outside, None, Default::default());
        settle(cx);
        assert!(!there("preview-controls", cx));
        cx.simulate_mouse_move(frame.center(), None, Default::default());
        settle(cx);
        assert!(there("preview-controls", cx));
        told(&backend);
        cx.simulate_click(frame.center(), Default::default());
        settle(cx);
        assert_eq!(
            told(&backend),
            ["paused=true"],
            "the picture is a button too"
        );
    }

    #[gpui_kit::test]
    fn dead_streams_are_replaced_once(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        click("preview-play", cx);
        say(&backend, cx, |status| status.error = Some("403".into()));
        assert_eq!(
            asked(&backend),
            ["preview abc fresh=false", "preview abc fresh=true"]
        );
        assert!(!there("preview-retry", cx));
        say(&backend, cx, |status| status.error = Some("403".into()));
        assert_eq!(asked(&backend).len(), 2);
        assert!(there("preview-retry", cx));
        let ends = told(&backend)
            .iter()
            .filter(|what| *what == "stopped")
            .count();
        assert_eq!(ends, 2);
        click("preview-retry", cx);
        assert_eq!(asked(&backend).len(), 3);
    }

    #[gpui_kit::test]
    fn an_error_while_it_plays_is_shown(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        click("preview-play", cx);
        show_picture(&backend, cx);
        say(&backend, cx, |status| status.error = Some("gone".into()));
        assert_eq!(asked(&backend).len(), 1);
        assert!(there("preview-retry", cx));
    }

    #[gpui_kit::test]
    fn without_mpv_there_is_no_preview(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        *backend.previewing.borrow_mut() = Err(PreviewError::NoLibrary("missing".into()));
        click("preview-play", cx);
        assert!(!there("preview", cx));
        // It may have been installed in the meantime.
        click("trimmer-close", cx);
        click("open-trimmer", cx);
        assert!(there("preview-play", cx));
    }

    #[gpui_kit::test]
    fn only_youtube_has_previews(cx: &mut TestAppContext) {
        let mut media = video();
        media.webpage_url_domain = Some("vimeo.com".into());
        let (_, _, cx) = open_found(media, cx);
        click("open-trimmer", cx);
        assert!(there("trimmer-close", cx) && !there("preview", cx));
    }
}

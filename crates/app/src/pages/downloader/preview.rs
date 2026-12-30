//! Watching a video before downloading it.

use crate::images::ImageSize;
use crate::state::AppState;
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::slider::Slider;
use crate::ui::spinner::Spinner;
use crate::ui::theme::{
    UiTheme,
    primitives::{dismiss, text},
};
use crate::widgets::thumbnail::Thumbnail;
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::base::{POPUP_PRIORITY, layer_priority};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, Context, Div, FocusHandle, FontWeight, KeyDownEvent, MouseButton,
    MouseUpEvent, Pixels, RenderImage, ScrollDelta, ScrollEvent, Subscription, Task,
    TestSupportExt as _, Window, anchored, black, canvas, deferred, div, img, point, px,
};
use image::{Frame, RgbaImage};
use neodlp_core::logic::format;
use neodlp_core::logic::media::Media;
use neodlp_core::preview::player::{Picture, Player, PreviewError, Status};
use neodlp_core::preview::source::Source;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long the controls stay after the pointer has moved.
const CONTROLS_STAY: Duration = Duration::from_millis(2500);
/// After it has left. A dragged handle may come back.
const CONTROLS_LINGER: Duration = Duration::from_millis(400);
/// How far the arrow keys go, in seconds.
const SEEK_STEP: f64 = 10.;
/// One press of a key, or one notch of the wheel.
const VOLUME_STEP: f64 = 0.05;
/// How long the player's own time isn't believed after seeking. It reports the old one for a while.
const SEEK_PATIENCE: Duration = Duration::from_secs(5);
/// No screen shows more than this, and every picture goes through the memory.
const MAX_SIZE: (f32, f32) = (3840., 2160.);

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
    /// Whether `media` has anything to play.
    playable: bool,
    stage: Stage,
    /// What the video shows right now.
    picture: Option<Arc<RenderImage>>,
    volume: f64,
    muted: bool,
    /// The pointer was used a moment ago.
    active: bool,
    on_controls: bool,
    hiding: Option<Task<()>>,
    focus: FocusHandle,
    /// What the pointer has given the focus to, unlike the Tab key.
    clicked: Option<FocusHandle>,
    /// Where it was told to go, and when.
    target: Option<(f64, Instant)>,
    fullscreen: Fullscreen,
    /// Of the pictures, in pixels of the screen.
    size: (u32, u32),
    /// Opens the player and follows it.
    following: Option<Task<()>>,
    _bounds: Subscription,
}

/// The system changes the window some time after it was asked, or on its own.
#[derive(Default)]
struct Fullscreen {
    /// The video fills the window.
    on: bool,
    /// The window was made to fill the screen for it.
    window_asked: bool,
    /// The window did so.
    window_seen: bool,
}

impl Preview {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.on_release(|this, cx| this.forget_picture(cx)).detach();
        Self {
            media: None,
            playable: false,
            stage: Stage::Idle,
            picture: None,
            volume: 1.,
            muted: false,
            active: false,
            on_controls: false,
            hiding: None,
            focus: cx.focus_handle().tab_stop(true),
            clicked: None,
            target: None,
            fullscreen: Fullscreen::default(),
            size: (0, 0),
            following: None,
            _bounds: cx.observe_window_bounds(window, Self::window_changed),
        }
    }

    /// Another video ends the one that is playing.
    pub fn show(&mut self, media: Option<Media>, window: &mut Window, cx: &mut Context<Self>) {
        if self.media != media {
            self.stop(window, cx);
            self.playable = media.as_ref().is_some_and(Source::exists);
            self.media = media;
            cx.notify();
        }
    }

    pub fn stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_fullscreen(window, cx);
        if matches!(self.stage, Stage::Idle) {
            return;
        }
        self.stage = Stage::Idle;
        (self.following, self.target) = (None, None);
        (self.active, self.on_controls, self.hiding) = (false, false, None);
        self.forget_picture(cx);
        cx.notify();
    }

    fn enter_fullscreen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.fullscreen.on = true;
        self.fullscreen.window_seen = window.is_fullscreen();
        if !window.is_fullscreen() {
            self.fullscreen.window_asked = true;
            window.toggle_fullscreen();
        }
        // Escape has to work after the button is gone.
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn leave_fullscreen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.fullscreen.on) {
            self.restore_window(window);
            cx.notify();
        }
    }

    fn restore_window(&mut self, window: &mut Window) {
        if self.fullscreen.window_asked && window.is_fullscreen() {
            self.fullscreen.window_asked = false;
            window.toggle_fullscreen();
        }
    }

    fn window_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.is_fullscreen() {
            self.fullscreen.window_seen = true;
            if !self.fullscreen.on {
                // It was left before the window got there.
                self.restore_window(window);
            }
        } else if std::mem::take(&mut self.fullscreen.window_seen) {
            // Also if the system was asked, such as with its own shortcut.
            self.fullscreen = Fullscreen::default();
            cx.notify();
        }
    }

    /// Shows the controls for a while.
    fn touch(&mut self, stay: Duration, cx: &mut Context<Self>) {
        self.active = true;
        self.hiding = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(stay).await;
            let _ = this.update(cx, |this, cx| {
                this.active = false;
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// The player draws exactly as many pixels as there are on the screen.
    fn resize(&mut self, bounds: Bounds<Pixels>, scale: f32) {
        let (width, height) = (
            f32::from(bounds.size.width) * scale,
            f32::from(bounds.size.height) * scale,
        );
        let limit = (MAX_SIZE.0 / width).min(MAX_SIZE.1 / height).min(1.);
        let side = |side: f32| (side * limit).round() as u32;
        let size = (side(width), side(height));
        if size.0 > 0 && size.1 > 0 && size != self.size {
            self.size = size;
            if let Stage::Playing { player, .. } = &self.stage {
                player.set_size(size.0, size.1);
            }
        }
    }

    /// GPUI keeps its own copy until told otherwise.
    fn forget_picture(&mut self, cx: &mut App) {
        if let Some(picture) = self.picture.take() {
            cx.drop_image(picture, None);
        }
    }

    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(media) = self.media.clone() else {
            return;
        };
        // The button that started it is about to go.
        self.focus.focus(window, cx);
        self.target = None;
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
                    let started = status.time > 0.;
                    let shown = this.update(cx, |this, cx| {
                        this.follow(picture, status, cx);
                        started || this.picture.is_some()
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
        if self.size != (0, 0) {
            player.set_size(self.size.0, self.size.1);
        }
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
        if let Some((time, since)) = self.target {
            let waited = cx.background_executor().now() - since;
            if (status.time - time).abs() < 1. || status.ended || waited >= SEEK_PATIENCE {
                self.target = None;
            } else {
                status.time = time;
            }
        }
        let image = picture
            .and_then(|picture| RgbaImage::from_raw(picture.width, picture.height, picture.pixels));
        if let Some(image) = image {
            self.forget_picture(cx);
            self.picture = Some(Arc::new(RenderImage::new(vec![Frame::new(image)])));
        }
        cx.notify();
    }

    /// Keys for the player, whatever part of the dialog has the focus.
    pub fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Stage::Playing { status, .. } = &self.stage else {
            return;
        };
        if event.keystroke.modifiers.modified() {
            return;
        }
        let time = status.time;
        match event.keystroke.key.as_str() {
            "space" => {
                let focused = window.focused(cx);
                let is_ours = focused.is_none()
                    || focused.as_ref() == Some(&self.focus)
                    || focused == self.clicked;
                if !is_ours {
                    // Someone went to this control with the keyboard to use it.
                    return;
                }
                if !event.is_held {
                    self.toggle(window, cx);
                    self.touch(CONTROLS_STAY, cx);
                }
            }
            "f" => {
                if !event.is_held {
                    self.toggle_fullscreen(window, cx);
                }
            }
            "right" => self.jump(time + SEEK_STEP, cx),
            "left" => self.jump(time - SEEK_STEP, cx),
            "up" => self.change_volume(VOLUME_STEP, cx),
            "down" => self.change_volume(-VOLUME_STEP, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn jump(&mut self, to: f64, cx: &mut Context<Self>) {
        let Stage::Playing { status, .. } = &self.stage else {
            return;
        };
        let to = to.min(status.duration).max(0.);
        if status.duration > 0. && to != status.time {
            self.seek(to, cx);
        }
    }

    fn change_volume(&mut self, by: f64, cx: &mut Context<Self>) {
        let old = self.loudness();
        // Without the errors of adding fractions.
        let new = ((old + by).clamp(0., 1.) * 10_000.).round() / 10_000.;
        if new == old {
            self.touch(CONTROLS_STAY, cx);
        } else {
            self.set_volume(new, false, cx);
        }
    }

    fn scroll(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let notches = match event.delta {
            // One notch of a wheel are three lines.
            ScrollDelta::Lines(lines) => f64::from(lines.y) / 3.,
            ScrollDelta::Pixels(pixels) => f64::from(f32::from(pixels.y)) / 60.,
        };
        if notches != 0. {
            self.change_volume(notches * VOLUME_STEP, cx);
            // The dialog stays where it is.
            cx.stop_propagation();
        }
    }

    fn toggle_fullscreen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.fullscreen.on {
            self.leave_fullscreen(window, cx);
        } else {
            self.enter_fullscreen(window, cx);
        }
    }

    fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &mut self.stage {
            Stage::Playing { player, status } => {
                let play = status.paused || status.ended;
                if status.ended {
                    player.seek(0.);
                }
                player.set_paused(!play);
            }
            Stage::Opening => {}
            _ => self.open(window, cx),
        }
    }

    fn seek(&mut self, time: f64, cx: &mut Context<Self>) {
        if let Stage::Playing { player, status } = &mut self.stage {
            player.seek(time);
            // The handle stays under the pointer.
            status.time = time;
            self.target = Some((time, cx.background_executor().now()));
            self.touch(CONTROLS_STAY, cx);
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
        self.touch(CONTROLS_STAY, cx);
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
        let (fullscreen_icon, fullscreen_label) = if self.fullscreen.on {
            (LucideIcon::Minimize, "Exit Fullscreen")
        } else {
            (LucideIcon::Maximize, "Fullscreen")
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
            // Presses here don't pause the video. The player below still has to notice the
            // pointer, or it would hide the controls.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            // Nor does the wheel change the volume, except in the volume's own area.
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_hover(cx.listener(|this, on_controls, _, cx| {
                this.on_controls = *on_controls;
                cx.notify();
            }))
            .child(
                button("preview-toggle", icon, label)
                    .on_click(cx.listener(|this, _, window, cx| this.toggle(window, cx))),
            )
            .child(time(status.time))
            .child(
                div().flex_1().child(
                    Slider::new("preview-time")
                        .aria_label("Position")
                        .range(0., status.duration.max(1.))
                        .step(1.)
                        .value(status.time)
                        .buffered(status.buffered)
                        .disabled(status.duration <= 0.)
                        .on_change(cx.listener(|this, values: &[f64], _, cx| {
                            this.seek(values[0], cx);
                        })),
                ),
            )
            .child(time(status.duration))
            .child(
                div()
                    .id("preview-volume-area")
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(theme.space(2.))
                    .on_scroll(cx.listener(|this, event, _, cx| this.scroll(event, cx)))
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
                    ),
            )
            .child(
                button("preview-fullscreen", fullscreen_icon, fullscreen_label).on_click(
                    cx.listener(|this, _, window, cx| this.toggle_fullscreen(window, cx)),
                ),
            )
    }
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let Some(media) = self.media.as_ref().filter(|_| self.playable) else {
            return no_preview("There is no stream that can be previewed.", cx).into_any_element();
        };
        let fullscreen = self.fullscreen.on;
        let radius = if fullscreen { px(0.) } else { theme.radius.lg };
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
                    .on_click(cx.listener(|this, _, window, cx| this.open(window, cx)));
                (Some(centered(play.into_any_element())), None)
            }
            Stage::Opening => (Some(spinner()), None),
            Stage::Failed(error) => {
                let retry = Button::new("preview-retry")
                    .size(ButtonSize::Sm)
                    .label("Try Again")
                    .on_click(cx.listener(|this, _, window, cx| this.open(window, cx)));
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
                // A button keeps the focus after a click, which mustn't keep the controls.
                let by_keyboard =
                    window.last_input_was_keyboard() && self.focus.contains_focused(window, cx);
                let used = self.active || self.on_controls || by_keyboard;
                let controls = (used || status.paused || status.ended)
                    .then(|| self.controls(&status.clone(), cx));
                (status.loading.then(spinner), controls)
            }
        };
        let playing = matches!(self.stage, Stage::Playing { .. });
        if playing
            && controls.is_none()
            && self.focus.contains_focused(window, cx)
            && !self.focus.is_focused(window)
        {
            // The focus would go with the button or slider that has it, and with it the keys.
            self.focus.focus(window, cx);
        }
        let measure = {
            let this = cx.entity();
            canvas(
                move |bounds, window, cx| {
                    let scale = window.scale_factor();
                    this.update(cx, |this, _| this.resize(bounds, scale));
                },
                {
                    let this = cx.entity();
                    move |_, _, window, _| {
                        window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                            if phase.capture() {
                                let clicked = window.focused(cx);
                                this.update(cx, |this, _| this.clicked = clicked);
                            }
                        });
                    }
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full()
        };
        let frame = div().id("preview").track_focus(&self.focus).relative();
        let frame = dismiss::on_escape(frame, {
            let this = cx.entity();
            move |window, cx| {
                this.update(cx, |this, cx| {
                    let on = this.fullscreen.on;
                    this.leave_fullscreen(window, cx);
                    on
                })
            }
        });
        let frame = frame
            .rounded(radius)
            .when(self.picture.is_some() || fullscreen, |frame| {
                frame.bg(black())
            })
            .on_mouse_move(cx.listener(|this, _, _, cx| this.touch(CONTROLS_STAY, cx)))
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if !hovered {
                    this.touch(CONTROLS_LINGER, cx);
                }
            }))
            .when(playing, |frame| {
                frame
                    .on_click(cx.listener(|this, _, window, cx| this.toggle(window, cx)))
                    // Before the sliders and buttons in it.
                    .capture_key_down(
                        cx.listener(|this, event, window, cx| this.key(event, window, cx)),
                    )
                    .on_scroll(cx.listener(|this, event, _, cx| this.scroll(event, cx)))
            })
            .child(measure)
            .child(background)
            .children(overlay)
            .children(controls);
        let place = div().w_full().aspect_ratio(16. / 9.);
        if fullscreen {
            let viewport = window.viewport_size();
            let frame = frame
                .occlude()
                .w(viewport.width)
                .h(viewport.height)
                .test_support();
            // Without the dialog's own layer it would be painted behind it.
            let above_dialog = layer_priority(POPUP_PRIORITY);
            let above = anchored().position(point(px(0.), px(0.))).child(frame);
            place
                .child(deferred(above).with_priority(above_dialog))
                .into_any_element()
        } else {
            place
                .child(frame.size_full().test_support())
                .into_any_element()
        }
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
    use gpui_kit::{ElementId, Pixels, Point, TestAppContext, VisualTestContext, point, px};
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
        let told = std::mem::take(&mut *backend.played.lock().unwrap());
        let sizes = |what: &String| !what.starts_with("size ");
        told.into_iter().filter(sizes).collect()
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

    fn press(keys: &str, cx: &mut VisualTestContext) {
        cx.simulate_keystrokes(keys);
        settle(cx);
    }

    /// Presses and releases the key, as buttons react to the release.
    fn space(cx: &mut VisualTestContext) {
        let keystroke = gpui_kit::Keystroke::parse("space").unwrap();
        cx.simulate_event(gpui_kit::KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        cx.simulate_event(gpui_kit::KeyUpEvent { keystroke });
        settle(cx);
    }

    fn playing(backend: &FakeBackend, cx: &mut VisualTestContext) {
        click("preview-play", cx);
        show_picture(backend, cx);
        say(backend, cx, |status| {
            (status.time, status.duration) = (50., 100.)
        });
        told(backend);
    }

    fn click_at(id: &'static str, cx: &mut VisualTestContext) {
        let center = cx.update(|window, _| window.find(id).bounds().center());
        cx.simulate_mouse_move(center, None, Default::default());
        cx.simulate_click(center, Default::default());
        settle(cx);
    }

    #[gpui_kit::test]
    fn the_space_bar_always_plays_and_pauses(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        playing(&backend, cx);
        space(cx);
        assert_eq!(
            told(&backend),
            ["paused=true"],
            "right after it was started"
        );
        // Nothing that could take the focus.
        let corner = cx.update(|window, _| window.find("preview").bounds().origin);
        say(&backend, cx, |status| status.paused = true);
        cx.simulate_click(corner - point(px(8.), px(8.)), Default::default());
        settle(cx);
        space(cx);
        assert_eq!(told(&backend), ["paused=false"], "after the dialog");
        // Whatever was clicked before.
        for id in [
            "preview",
            "preview-mute",
            "preview-volume",
            "preview-time",
            "trim-stamps",
        ] {
            say(&backend, cx, |status| status.paused = true);
            click_at(id, cx);
            told(&backend);
            space(cx);
            assert_eq!(told(&backend), ["paused=false"], "after {id}");
        }
    }

    /// The button or slider goes with the controls, and mustn't take the keys with it.
    #[gpui_kit::test]
    fn the_keys_still_work_once_the_controls_are_hidden(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        playing(&backend, cx);
        for id in ["preview-mute", "preview-volume"] {
            let video = cx.update(|window, _| window.find("preview").bounds().center());
            cx.simulate_mouse_move(video, None, Default::default());
            settle(cx);
            click_at(id, cx);
            let outside = cx.update(|window, _| window.find("trim-stamps").bounds().center());
            cx.simulate_mouse_move(outside, None, Default::default());
            cx.executor().advance_clock(CONTROLS_STAY);
            settle(cx);
            assert!(!there("preview-controls", cx), "after {id}");
            told(&backend);
            space(cx);
            assert_eq!(told(&backend), ["paused=true"], "after {id}");
        }
    }

    #[gpui_kit::test]
    fn a_button_reached_with_the_keyboard_keeps_the_space_bar(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        playing(&backend, cx);
        say(&backend, cx, |status| status.paused = true);
        // The first button is the one that plays, the next the position, then the sound.
        press("tab tab tab", cx);
        space(cx);
        assert_eq!(told(&backend), ["volume=0"]);
    }

    #[gpui_kit::test]
    fn a_held_space_bar_counts_once(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        playing(&backend, cx);
        for is_held in [false, true, true] {
            cx.simulate_event(gpui_kit::KeyDownEvent {
                keystroke: gpui_kit::Keystroke::parse("space").unwrap(),
                is_held,
                prefer_character_input: false,
            });
        }
        assert_eq!(told(&backend), ["paused=true"]);
    }

    #[gpui_kit::test]
    fn the_arrows_seek_and_change_the_volume(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        playing(&backend, cx);
        // Faster than the player, which still reports the old time.
        press("right right", cx);
        say(&backend, cx, |status| status.time = 50.1);
        press("right", cx);
        assert_eq!(told(&backend), ["seek 60", "seek 70", "seek 80"]);
        say(&backend, cx, |status| status.time = 80.);
        press("left", cx);
        say(&backend, cx, |status| status.time = 70.);
        assert_eq!(told(&backend), ["seek 70"]);
        press("right right right right", cx);
        assert_eq!(told(&backend), ["seek 80", "seek 90", "seek 100"]);
        say(&backend, cx, |status| status.time = 4.);
        cx.executor().advance_clock(Duration::from_secs(10));
        say(&backend, cx, |status| status.time = 5.);
        press("left", cx);
        assert_eq!(told(&backend), ["seek 0"]);

        press("up", cx);
        assert!(told(&backend).is_empty(), "it is at its loudest");
        press("down down up", cx);
        assert_eq!(told(&backend), ["volume=0.95", "volume=0.9", "volume=0.95"]);
        assert!(there("preview-controls", cx), "so that it can be seen");
        click("preview-mute", cx);
        told(&backend);
        press("up", cx);
        assert_eq!(told(&backend), ["volume=0.05"], "from silence");
    }

    #[gpui_kit::test]
    fn f_fills_the_screen_and_the_keys_still_work_there(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        playing(&backend, cx);
        press("f", cx);
        assert_eq!(is_fullscreen(cx), (true, true));
        press("right", cx);
        space(cx);
        assert_eq!(told(&backend), ["seek 60", "paused=true"]);
        press("f", cx);
        assert_eq!(is_fullscreen(cx), (false, false));
        press("ctrl-f", cx);
        assert_eq!(is_fullscreen(cx), (false, false));
    }

    #[gpui_kit::test]
    fn typing_a_time_does_not_reach_the_player(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        playing(&backend, cx);
        let field = cx.update(|window, _| window.find_by_label("Trim Start").bounds());
        cx.simulate_click(field.center(), Default::default());
        settle(cx);
        press("left right up down f", cx);
        space(cx);
        assert!(told(&backend).is_empty());
        assert_eq!(is_fullscreen(cx), (false, false));
    }

    #[gpui_kit::test]
    fn the_keys_do_nothing_before_it_plays(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        press("f right up", cx);
        assert_eq!(is_fullscreen(cx), (false, false));
        assert!(told(&backend).is_empty() && asked(&backend).is_empty());
    }

    #[gpui_kit::test]
    fn the_mouse_wheel_changes_the_volume(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        playing(&backend, cx);
        let scroll = |id: &'static str, delta: ScrollDelta, cx: &mut VisualTestContext| {
            let position = cx.update(|window, _| window.find(id).bounds().center());
            cx.simulate_mouse_move(position, None, Default::default());
            settle(cx);
            cx.simulate_event(ScrollEvent {
                position,
                delta,
                ..Default::default()
            });
            settle(cx);
        };
        // One notch are three lines.
        scroll("preview", ScrollDelta::Lines(point(0., -3.)), cx);
        scroll("preview-volume", ScrollDelta::Lines(point(0., -3.)), cx);
        scroll("preview", ScrollDelta::Lines(point(0., 3.)), cx);
        assert_eq!(told(&backend), ["volume=0.95", "volume=0.9", "volume=0.95"]);
        // Touchpads send many small steps.
        scroll("preview", ScrollDelta::Pixels(point(px(0.), px(-12.))), cx);
        assert_eq!(told(&backend), ["volume=0.94"]);
    }

    #[gpui_kit::test]
    fn on_the_control_bar_the_wheel_only_works_at_the_volume(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        playing(&backend, cx);
        say(&backend, cx, |status| status.paused = true);
        for (id, heard) in [
            ("preview-toggle", false),
            ("preview-time", false),
            ("preview-controls", false),
            ("preview-fullscreen", false),
            ("preview-mute", true),
            ("preview-volume", true),
        ] {
            let position = cx.update(|window, _| window.find(id).bounds().center());
            cx.simulate_mouse_move(position, None, Default::default());
            settle(cx);
            cx.simulate_event(ScrollEvent {
                position,
                delta: ScrollDelta::Lines(point(0., -3.)),
                ..Default::default()
            });
            settle(cx);
            assert_eq!(!told(&backend).is_empty(), heard, "at {id}");
        }
    }

    #[gpui_kit::test]
    fn the_bar_is_full_once_everything_is_loaded(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        playing(&backend, cx);
        say(&backend, cx, |status| {
            (status.buffered, status.paused) = (100., true)
        });
        let (bar, loaded) = cx.update(|window, _| {
            let loaded = window.find("preview-time-buffered").bounds();
            (window.find("preview-time").bounds(), loaded)
        });
        assert_eq!(loaded.right(), bar.right());
    }

    #[gpui_kit::test]
    fn the_bar_shows_what_is_loaded(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        playing(&backend, cx);
        say(&backend, cx, |status| {
            (status.buffered, status.paused) = (75., true)
        });
        let (bar, loaded) = cx.update(|window, _| {
            let loaded = window.find("preview-time-buffered").bounds();
            (window.find("preview-time").bounds(), loaded)
        });
        assert!((loaded.right() - bar.left() - bar.size.width * 0.75).abs() < px(6.));
    }

    fn move_to(position: Point<Pixels>, cx: &mut VisualTestContext) {
        cx.simulate_mouse_move(position, None, Default::default());
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
    }

    /// The bar used to hide the player from the pointer, and so hid itself.
    #[gpui_kit::test]
    fn the_controls_stay_while_the_pointer_is_on_them(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        click("preview-play", cx);
        show_picture(&backend, cx);
        let frame = cx.update(|window, _| window.find("preview").bounds());
        move_to(frame.center(), cx);
        let bar = cx.update(|window, _| window.find("preview-controls").bounds());
        for step in 0..6 {
            move_to(bar.center() + point(px(step as f32), px(0.)), cx);
            assert!(there("preview-controls", cx), "move {step}");
        }
    }

    #[gpui_kit::test]
    fn a_used_control_does_not_keep_the_controls(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        click("preview-play", cx);
        show_picture(&backend, cx);
        let frame = cx.update(|window, _| window.find("preview").bounds());
        move_to(frame.center(), cx);
        let mute = cx.update(|window, _| window.find("preview-mute").bounds());
        move_to(mute.center(), cx);
        cx.simulate_click(mute.center(), Default::default());
        move_to(frame.origin - point(px(5.), px(5.)), cx);
        settle(cx);
        settle(cx);
        assert!(!there("preview-controls", cx));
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
    fn every_site_with_streams_has_previews(cx: &mut TestAppContext) {
        let mut media = video();
        media.webpage_url_domain = Some("vimeo.com".into());
        let (_, backend, cx) = open_found(media, cx);
        click("open-trimmer", cx);
        click("preview-play", cx);
        assert_eq!(asked(&backend).len(), 1);
    }

    #[gpui_kit::test]
    fn without_streams_there_is_no_preview(cx: &mut TestAppContext) {
        let mut media = video();
        for format in &mut media.formats {
            format.url = None;
        }
        let (_, _, cx) = open_found(media, cx);
        click("open-trimmer", cx);
        assert!(there("trimmer-close", cx) && !there("preview", cx));
    }

    #[gpui_kit::test]
    fn sound_alone_plays_over_the_thumbnail(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        click("preview-play", cx);
        say(&backend, cx, |status| {
            (status.time, status.duration) = (3., 100.)
        });
        assert!(there("trim-preview", cx) && !there("preview-loading", cx));
        // It has worked, so other streams wouldn't help.
        say(&backend, cx, |status| status.error = Some("gone".into()));
        assert_eq!(asked(&backend).len(), 1);
    }

    fn is_fullscreen(cx: &mut VisualTestContext) -> (bool, bool) {
        cx.update(|window, _| {
            let fills = window.find("preview").bounds().size == window.viewport_size();
            (window.is_fullscreen(), fills)
        })
    }

    #[gpui_kit::test]
    fn the_video_fills_the_screen_and_comes_back(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        click("preview-play", cx);
        show_picture(&backend, cx);
        say(&backend, cx, |status| status.paused = true);
        assert_eq!(is_fullscreen(cx), (false, false));
        click("preview-fullscreen", cx);
        assert_eq!(is_fullscreen(cx), (true, true));
        cx.update(|window, _| {
            window.find_by_label("Exit Fullscreen");
        });
        click("preview-fullscreen", cx);
        assert_eq!(is_fullscreen(cx), (false, false));

        // Escape only leaves the fullscreen, and then closes the dialog.
        click("preview-fullscreen", cx);
        cx.simulate_keystrokes("escape");
        settle(cx);
        assert_eq!(is_fullscreen(cx), (false, false));
        assert!(!told(&backend).contains(&"stopped".to_owned()));
        cx.simulate_keystrokes("escape");
        settle(cx);
        assert!(!there("trimmer-close", cx));
        assert!(told(&backend).contains(&"stopped".to_owned()));
    }

    #[gpui_kit::test]
    fn the_fullscreen_ends_with_the_window_and_the_video(cx: &mut TestAppContext) {
        let (app, backend, cx) = open(cx);
        click("preview-play", cx);
        show_picture(&backend, cx);
        say(&backend, cx, |status| status.paused = true);
        click("preview-fullscreen", cx);
        // With the system's own shortcut.
        cx.update(|window, _| window.toggle_fullscreen());
        settle(cx);
        assert_eq!(is_fullscreen(cx), (false, false));

        click("preview-fullscreen", cx);
        backend.metadata.borrow_mut().as_mut().unwrap().id = Some("other".into());
        cx.update(|_, cx| {
            app.downloader
                .update(cx, |downloader, cx| downloader.request("https://b", cx))
        });
        settle(cx);
        assert!(!cx.update(|window, _| window.is_fullscreen()));
    }

    #[gpui_kit::test]
    fn the_pictures_are_as_large_as_the_player(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        click("preview-play", cx);
        let size = |cx: &mut VisualTestContext| {
            cx.update(|window, _| {
                let size = window.find("preview").bounds().size;
                let side = |side: Pixels| (f32::from(side) * window.scale_factor()).round();
                format!("size {}x{}", side(size.width), side(size.height))
            })
        };
        let last = |backend: &FakeBackend| {
            let told = backend.played.lock().unwrap();
            let sizes = told.iter().filter(|what| what.starts_with("size "));
            sizes.last().cloned()
        };
        assert_eq!(last(&backend), Some(size(cx)));
        show_picture(&backend, cx);
        say(&backend, cx, |status| status.paused = true);
        let small = size(cx);
        click("preview-fullscreen", cx);
        assert_ne!(small, size(cx));
        // The window of this test is higher than any screen.
        assert_eq!(last(&backend).as_deref(), Some("size 1296x2160"));
    }

    #[gpui_kit::test]
    fn the_controls_hide_when_the_pointer_rests(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        click("preview-play", cx);
        show_picture(&backend, cx);
        let frame = cx.update(|window, _| window.find("preview").bounds());
        move_to(frame.center(), cx);
        assert!(there("preview-controls", cx));
        for _ in 0..3 {
            settle(cx);
        }
        assert!(!there("preview-controls", cx));
        // The keyboard finds them again.
        cx.update(|window, cx| {
            window.click("trim-stamps", cx);
        });
        for _ in 0..20 {
            cx.simulate_keystrokes("tab");
            settle(cx);
            if there("preview-controls", cx) {
                return;
            }
        }
        panic!("the controls can't be reached");
    }
}

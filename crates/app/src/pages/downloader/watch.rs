//! Watching the found video in a dialog of its own, with the player of the trimmer.

use super::preview::Preview;
use super::state::Downloader;
use crate::state::AppState;
use crate::ui::button::{Button, ButtonSize};
use crate::ui::dialog::{
    DialogHandle, dialog_close, dialog_description, dialog_header, dialog_popup, dialog_title,
    dialog_with,
};
use crate::ui::theme::UiTheme;
use crate::ui::tooltip::{AnchoredTooltip as _, text_tooltip};
use crate::widgets::choice_card::creator;
use gpui_icons::LucideIcon;
use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Entity, KeyDownEvent, Pixels, Subscription, TestSupportExt as _, Window, div, px,
};
use neodlp_core::logic::media::{Media, MediaKind};
use neodlp_core::preview::source::Source;
use std::rc::Rc;

pub struct Watch {
    dialog: DialogHandle,
    downloader: Entity<Downloader>,
    preview: Entity<Preview>,
    /// What the dialog was opened for.
    video: Option<Rc<Media>>,
    /// The dialog is about to appear and has no focus to pass on yet.
    starting: bool,
    _subscription: Subscription,
}

impl Watch {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let downloader = AppState::get(cx).downloader;
        Self {
            _subscription: cx.observe_in(&downloader, window, Self::found_changed),
            dialog: DialogHandle::new(false),
            downloader,
            preview: cx.new(|cx| Preview::new(window, cx)),
            video: None,
            starting: false,
        }
    }

    /// Whether there is anything to watch.
    pub fn can_play(media: &Media) -> bool {
        media.kind != MediaKind::Playlist && Source::exists(media)
    }

    /// Opens the dialog and plays the video right away.
    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let found = self.downloader.read(cx).found();
        let Some(media) = found.map(|found| found.media.clone()) else {
            return;
        };
        self.preview.update(cx, |preview, cx| {
            preview.show(Some((*media).clone()), window, cx)
        });
        self.video = Some(media);
        self.starting = true;
        self.dialog.open(window, cx);
        cx.notify();
    }

    /// The dialog goes with its video.
    fn found_changed(
        &mut self,
        downloader: Entity<Downloader>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(video) = &self.video else {
            return;
        };
        let found = downloader.read(cx).found();
        if !found.is_some_and(|found| Rc::ptr_eq(&found.media, video)) {
            self.dialog.close(window, cx);
            self.end(window, cx);
        }
    }

    fn end(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.video = None;
        self.starting = false;
        self.preview
            .update(cx, |preview, cx| preview.show(None, window, cx));
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.preview
            .update(cx, |preview, cx| preview.key(event, window, cx));
    }
}

/// The button on the thumbnail.
pub fn play_button(watch: &Entity<Watch>) -> Button {
    let watch = watch.clone();
    Button::new("play-video")
        .size(ButtonSize::Icon)
        .icon(LucideIcon::Play)
        .aria_label("Play Video")
        .on_click(move |_, window, cx| watch.update(cx, |watch, cx| watch.open(window, cx)))
        .anchored_tooltip(|_, cx| text_tooltip("Play Video".into(), cx))
}

/// The dialog's width, for a picture as large as it can be without having to scroll. The picture's
/// sides are whole pixels: the player can't draw others, and black would show through at an edge.
fn width(window: &Window, theme: &UiTheme) -> Pixels {
    let window = window.viewport_size();
    // The space around the picture and its frame, and that of the dialog in the window.
    let (sides, margins) = (theme.space(12.) + px(2.), theme.space(8.));
    let by_height = (window.height - theme.space(44.)) * (16. / 9.);
    let picture = by_height
        .min(window.width - margins - sides)
        .min(theme.space(212.))
        .max(theme.space(64.));
    px((f32::from(picture) / 16.).floor() * 16.) + sides
}

impl Render for Watch {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.dialog.is_open() && self.video.is_some() {
            // However it was closed, nobody sees or hears it any more.
            self.end(window, cx);
        }
        let video = self.video.clone();
        let preview = self.preview.clone();
        let space = cx.listener(|this, event: &KeyDownEvent, window, cx| {
            // Before a button that was clicked last takes it for another click.
            if event.keystroke.key == "space" {
                this.key(event, window, cx);
            }
        });
        let others = cx.listener(Self::key);
        let dialog = dialog_with(
            "watch",
            &self.dialog,
            |window, cx| {
                let theme = UiTheme::read(cx).clone();
                let title = video.as_ref().and_then(|video| video.title.clone());
                let title = title.filter(|title| !title.is_empty());
                let by = video.as_ref().map(|video| creator(video).to_owned());
                dialog_popup("watch-popup", "Play Video", cx)
                    .test_support()
                    .max_w(width(window, &theme))
                    .child(
                        dialog_header(cx)
                            // Clear of the button that closes it.
                            .pr(theme.space(8.))
                            .child(
                                dialog_title("watch-title", cx)
                                    .truncate()
                                    .child(title.unwrap_or_else(|| "UNTITLED".into())),
                            )
                            .children(
                                by.map(|by| dialog_description("watch-description", cx).child(by)),
                            ),
                    )
                    .child(preview)
                    .child(dialog_close("watch-close", cx))
            },
            window,
            cx,
        );
        if std::mem::take(&mut self.starting) {
            // Only now, as the dialog has just taken the focus, which the player needs.
            self.preview
                .update(cx, |preview, cx| preview.open(window, cx));
        }
        div()
            .capture_key_down(space)
            .on_key_down(others)
            .child(dialog)
    }
}

#[cfg(test)]
mod tests {
    use crate::state::AppState;
    use crate::testing::{FakeBackend, click, open_found, playlist, settle, video};
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{TestAppContext, VisualTestContext, px};
    use neodlp_core::preview::player::{Picture, PreviewError};
    use std::rc::Rc;

    fn there(id: &'static str, cx: &mut VisualTestContext) -> bool {
        cx.update(|window, _| window.try_find(id).is_some())
    }

    fn told(backend: &FakeBackend) -> Vec<String> {
        let told = std::mem::take(&mut *backend.played.lock().unwrap());
        let sizes = |what: &String| !what.starts_with("size ");
        told.into_iter().filter(sizes).collect()
    }

    fn asked(backend: &FakeBackend) -> usize {
        let calls = backend.calls().into_iter();
        calls.filter(|call| call.starts_with("preview")).count()
    }

    fn open(cx: &mut TestAppContext) -> (AppState, Rc<FakeBackend>, &mut VisualTestContext) {
        let (app, backend, cx) = open_found(video(), cx);
        click("play-video", cx);
        let feed = backend.feeds.borrow().last().unwrap().clone();
        feed.show(Picture {
            width: 16,
            height: 9,
            pixels: vec![255; 16 * 9 * 4],
        });
        feed.update(|status| (status.time, status.duration) = (50., 100.));
        settle(cx);
        (app, backend, cx)
    }

    #[gpui_kit::test]
    fn the_button_is_at_the_bottom_right_of_the_thumbnail(cx: &mut TestAppContext) {
        let (_, backend, cx) = open_found(video(), cx);
        cx.update(|window, _| {
            let thumbnail = window.find("video-thumbnail").bounds();
            let gap = thumbnail.bottom_right() - window.find("play-video").bounds().bottom_right();
            assert!(gap.x > px(0.) && gap.x < px(16.), "{gap:?}");
            assert!(gap.y > px(0.) && gap.y < px(16.), "{gap:?}");
        });
        assert_eq!(asked(&backend), 0, "nothing is loaded before the click");
    }

    #[gpui_kit::test]
    fn it_plays_at_once_and_stops_with_the_dialog(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        assert_eq!(
            (asked(&backend), told(&backend)),
            (1, vec!["volume=1".into()])
        );
        assert!(there("preview-picture", cx) && !there("preview-play", cx));
        click("watch-close", cx);
        assert_eq!(told(&backend), ["stopped"]);
        assert!(!there("preview", cx));
        // And again.
        click("play-video", cx);
        assert_eq!(asked(&backend), 2);
        assert_eq!(told(&backend), ["volume=1"]);
    }

    /// Nothing in the dialog was clicked yet.
    #[gpui_kit::test]
    fn the_keys_work_from_the_start(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        told(&backend);
        cx.simulate_keystrokes("space right down");
        settle(cx);
        assert_eq!(told(&backend), ["paused=true", "seek 60", "volume=0.95"]);
        cx.simulate_keystrokes("f");
        settle(cx);
        assert!(cx.update(|window, _| window.is_fullscreen()));
        // Escape first leaves the fullscreen, then the dialog.
        cx.simulate_keystrokes("escape");
        settle(cx);
        assert!(!cx.update(|window, _| window.is_fullscreen()) && there("watch-close", cx));
        cx.simulate_keystrokes("escape");
        settle(cx);
        assert!(!there("watch-close", cx));
        assert_eq!(told(&backend), ["stopped"]);
    }

    /// Also after a click next to the picture.
    #[gpui_kit::test]
    fn the_space_bar_works_whatever_was_clicked(cx: &mut TestAppContext) {
        let (_, backend, cx) = open(cx);
        let title = cx.update(|window, _| window.find("preview").bounds().origin);
        cx.simulate_click(title - gpui_kit::point(px(8.), px(8.)), Default::default());
        settle(cx);
        told(&backend);
        cx.simulate_keystrokes("space");
        settle(cx);
        assert_eq!(told(&backend), ["paused=true"]);
    }

    /// The player draws whole pixels, and its background would show next to a smaller picture.
    #[gpui_kit::test]
    fn the_picture_has_whole_pixels_and_fits_the_window(cx: &mut TestAppContext) {
        let (_, _, cx) = open(cx);
        for (width, height) in [(1080., 680.), (1200., 763.), (1920., 1033.), (800., 1000.)] {
            cx.simulate_resize(gpui_kit::size(px(width), px(height)));
            settle(cx);
            let (picture, popup) = cx.update(|window, _| {
                let popup = window.find("watch-popup").bounds();
                (window.find("preview").bounds().size, popup.size)
            });
            let (w, h) = (f32::from(picture.width), f32::from(picture.height));
            assert_eq!(
                (w.fract(), h.fract()),
                (0., 0.),
                "{w}x{h} in {width}x{height}"
            );
            assert!(popup.height <= px(height - 32.), "{popup:?} in {height}");
        }
    }

    #[gpui_kit::test]
    fn another_search_closes_it(cx: &mut TestAppContext) {
        let (app, backend, cx) = open(cx);
        told(&backend);
        backend.metadata.borrow_mut().as_mut().unwrap().id = Some("other".into());
        cx.update(|_, cx| {
            app.downloader
                .update(cx, |downloader, cx| downloader.request("https://b", cx))
        });
        settle(cx);
        assert_eq!(told(&backend), ["stopped"]);
        assert!(there("play-video", cx) && !there("watch-close", cx));
    }

    /// The selection has nothing to do with it.
    #[gpui_kit::test]
    fn choosing_a_format_does_not_close_it(cx: &mut TestAppContext) {
        let (app, backend, cx) = open(cx);
        told(&backend);
        cx.update(|_, cx| {
            app.downloader.update(cx, |downloader, cx| {
                downloader.select(|selection| selection.choose_format("140"), cx)
            })
        });
        settle(cx);
        assert!(told(&backend).is_empty() && there("watch-close", cx));
    }

    #[gpui_kit::test]
    fn without_mpv_the_dialog_says_so(cx: &mut TestAppContext) {
        let (_, backend, cx) = open_found(video(), cx);
        *backend.previewing.borrow_mut() = Err(PreviewError::NoLibrary("missing".into()));
        click("play-video", cx);
        assert!(there("watch-close", cx) && !there("preview", cx));
    }

    #[gpui_kit::test]
    fn there_is_no_button_without_a_single_video_to_play(cx: &mut TestAppContext) {
        let (_, _, cx) = open_found(playlist(2), cx);
        assert!(!there("play-video", cx));
    }

    #[gpui_kit::test]
    fn there_is_no_button_without_streams(cx: &mut TestAppContext) {
        let mut media = video();
        for format in &mut media.formats {
            format.url = None;
        }
        let (_, _, cx) = open_found(media, cx);
        assert!(there("video-thumbnail", cx) && !there("play-video", cx));
    }
}

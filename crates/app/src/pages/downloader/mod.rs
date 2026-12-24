//! Search for a URL, choose what to download of it, and start that.

pub mod bottom_bar;
pub mod configuration;
pub mod options;
pub mod playlist;
pub mod search;
pub mod state;
pub mod trimmer;
pub mod video;

use super::container_width;
use crate::state::AppState;
use crate::ui::theme::{UiTheme, primitives::text};
use crate::widgets::split::Split;
use bottom_bar::BottomBar;
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Div, Entity, ListAlignment, ListState, Pixels, ScrollHandle, SharedString,
    Subscription, TestSupportExt as _, Window, div, linear_color_stop, linear_gradient, px,
};
use neodlp_core::logic::media::MediaKind;
use search::SearchCard;
use state::{Downloader, Found};
use std::rc::Rc;

/// Where Tailwind's `xl` begins.
const WIDE: Pixels = px(1280.);
/// About as high as a playlist's video is with the space below it. Scrolling needs to know how much
/// there is of what wasn't shown yet.
const VIDEO_HEIGHT: Pixels = px(91.);

pub struct DownloaderPage {
    downloader: Entity<Downloader>,
    search: Entity<SearchCard>,
    bottom_bar: Entity<BottomBar>,
    /// What the scroll positions belong to.
    shown: Option<Found>,
    left: ScrollHandle,
    right: ScrollHandle,
    videos: ListState,
    _subscription: Subscription,
}

impl DownloaderPage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let downloader = AppState::get(cx).downloader;
        let subscription = cx.observe(&downloader, |_, _, cx| cx.notify());
        Self {
            downloader,
            search: cx.new(|cx| SearchCard::new(window, cx)),
            bottom_bar: cx.new(|cx| BottomBar::new(window, cx)),
            shown: None,
            left: ScrollHandle::new(),
            right: ScrollHandle::new(),
            videos: ListState::new(0, ListAlignment::Top, px(200.)),
            _subscription: subscription,
        }
    }

    /// Another video is read from the top.
    fn show(&mut self, found: Option<Found>) {
        let media = |found: &Option<Found>| found.as_ref().map(|found| Rc::as_ptr(&found.media));
        if media(&self.shown) != media(&found) {
            self.left = ScrollHandle::new();
            self.right = ScrollHandle::new();
            let items = found
                .as_ref()
                .map(|found| playlist::list_items(&found.media));
            self.videos.reset(items.unwrap_or(0));
        }
        self.shown = found;
    }

    fn panels(&self, found: &Found, window: &Window, cx: &App) -> Split {
        let state = self.downloader.read(cx);
        let options = options::options(&self.downloader, found, &self.right, window, cx);
        let downloader = self.downloader.clone();
        let (share, left) = if found.media.kind == MediaKind::Playlist {
            // The list forgets this whenever its width changes.
            let list = self.videos.clone().with_uniform_item_height(VIDEO_HEIGHT);
            let videos = playlist::videos(&self.downloader, found, &list, window, cx);
            (state.shares.playlist, videos)
        } else {
            let metadata = video::metadata(found, &self.left, window, cx);
            (state.shares.video, metadata)
        };
        let is_playlist = found.media.kind == MediaKind::Playlist;
        Split::new("panels", share, left, options, move |share, _, cx| {
            downloader.update(cx, |downloader, cx| {
                if is_playlist {
                    downloader.shares.playlist = share;
                } else {
                    downloader.shares.video = share;
                }
                cx.notify();
            })
        })
    }
}

impl Render for DownloaderPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.show(self.downloader.read(cx).found().cloned());
        let panels = self
            .shown
            .as_ref()
            .map(|found| self.panels(found, window, cx));
        let theme = UiTheme::read(cx);
        let page = div()
            .id("downloader-page")
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .mx_auto()
                    .w_full()
                    .max_w(container_width(window))
                    .p(theme.space(4.))
                    .flex()
                    .flex_col()
                    .gap(theme.space(4.))
                    .child(self.search.clone())
                    .children(panels),
            );
        div()
            .relative()
            .size_full()
            .child(page)
            .when(self.shown.is_some(), |page| {
                page.child(self.bottom_bar.clone())
            })
    }
}

fn heading(icon: LucideIcon, title: impl Into<SharedString>, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    text::sm(div(), theme)
        .flex()
        .items_center()
        .gap(theme.space(2.))
        .child(
            lucide(icon)
                .size(theme.space(4.))
                .text_color(theme.colors.foreground),
        )
        .child(title.into())
}

fn columns(window: &Window) -> u16 {
    if window.viewport_size().width >= WIDE {
        3
    } else {
        2
    }
}

/// How high the panels get at most.
fn list_height(window: &Window) -> Pixels {
    let window = window.viewport_size();
    window.height * if window.width >= WIDE { 0.6 } else { 0.5 }
}

/// Lets the end be scrolled clear of the bottom bar.
fn spacer(cx: &App) -> Div {
    div().h(UiTheme::read(cx).space(12.))
}

/// Scrolls without a scrollbar and fades out at the top instead.
fn scroll_column(
    id: &'static str,
    handle: &ScrollHandle,
    content: Div,
    window: &Window,
    cx: &App,
) -> Div {
    let height = list_height(window);
    div()
        .relative()
        .child(
            div()
                .id(id)
                .test_support()
                .w_full()
                .max_h(height)
                .overflow_y_scroll()
                .track_scroll(handle)
                .child(content)
                .child(spacer(cx)),
        )
        .child(fade(-handle.offset().y, height, cx))
}

fn fade(scrolled: Pixels, height: Pixels, cx: &App) -> Div {
    let background = UiTheme::read(cx).colors.background;
    div()
        .absolute()
        .top_0()
        .left_0()
        .w_full()
        .h(scrolled.max(px(0.)).min(px(40.)).min(height * 0.12))
        .bg(linear_gradient(
            180.,
            linear_color_stop(background, 0.),
            linear_color_stop(background.opacity(0.), 1.),
        ))
}

fn extracted_from(extractor: Option<&str>, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let mut name = extractor.unwrap_or_default().chars();
    let name = match name.next() {
        Some(first) => first.to_uppercase().chain(name).collect(),
        None => String::from("Unknown"),
    };
    text::xs(div(), theme)
        .flex()
        .items_center()
        .gap(theme.space(2.))
        .text_color(theme.colors.muted_foreground)
        .child(
            lucide(LucideIcon::Info)
                .size(theme.space(3.))
                .text_color(theme.colors.muted_foreground),
        )
        .child(format!("Extracted from {name}"))
}

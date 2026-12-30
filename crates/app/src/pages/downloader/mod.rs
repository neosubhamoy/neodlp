//! Search for a URL, choose what to download of it, and start that.

pub mod bottom_bar;
pub mod configuration;
pub mod options;
pub mod playlist;
pub mod preview;
pub mod search;
pub mod state;
pub mod trimmer;
pub mod video;
pub mod watch;

use super::{WIDE, container_width};
use crate::state::AppState;
use crate::ui::theme::{UiTheme, primitives::text};
use crate::widgets::announcement;
use crate::widgets::split::Split;
use crate::widgets::sponsored;
use bottom_bar::BottomBar;
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Div, Entity, ListAlignment, ListState, Pixels, ScrollHandle, SharedString,
    Subscription, TestSupportExt as _, Window, div, linear_color_stop, linear_gradient, px,
};
use neodlp_core::logic::media::MediaKind;
use neodlp_core::sponsored::Slot;
use search::SearchCard;
use state::{Downloader, Found};
use std::rc::Rc;
use watch::Watch;

/// About as high as a playlist's video is with the space below it. Scrolling needs to know how much
/// there is of what wasn't shown yet.
const VIDEO_HEIGHT: Pixels = px(91.);

/// The bars at the top, the search and the space around it.
const ABOVE_BANNER: Pixels = px(240.);
/// About as high as an announcement is with the space below it.
const NEWS: Pixels = px(120.);

pub struct DownloaderPage {
    downloader: Entity<Downloader>,
    search: Entity<SearchCard>,
    bottom_bar: Entity<BottomBar>,
    watch: Entity<Watch>,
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
            watch: cx.new(|cx| Watch::new(window, cx)),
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
            let metadata = video::metadata(found, &self.watch, &self.left, window, cx);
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
        let news = match &panels {
            Some(_) => None,
            None => announcement::latest(cx),
        };
        let sponsored = match &panels {
            Some(_) => None,
            None => {
                let news = if news.is_some() { NEWS } else { px(0.) };
                sponsored::banner(Slot::Downloader, banner_height(window) - news, cx)
            }
        };
        let theme = UiTheme::read(cx);
        let page = div()
            .id("downloader-page")
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .mx_auto()
                    .w_full()
                    .min_h_full()
                    .max_w(container_width(window))
                    .p(theme.space(4.))
                    .flex()
                    .flex_col()
                    .gap(theme.space(4.))
                    .child(self.search.clone())
                    .children(panels)
                    .children(news)
                    .children(sponsored.map(|banner| {
                        div()
                            .flex_1()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(banner)
                    })),
            );
        div()
            .relative()
            .size_full()
            .child(page)
            .when(self.shown.is_some(), |page| {
                page.child(self.bottom_bar.clone())
                    .child(self.watch.clone())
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

/// What is left for a banner below the search.
fn banner_height(window: &Window) -> Pixels {
    window.viewport_size().height - ABOVE_BANNER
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

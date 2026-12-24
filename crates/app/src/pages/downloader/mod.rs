//! Search for a URL, choose what to download of it, and start that.

pub mod search;
pub mod state;

use super::container_width;
use crate::ui::theme::UiTheme;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, Window, div};
use search::SearchCard;

pub struct DownloaderPage {
    search: Entity<SearchCard>,
}

impl DownloaderPage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            search: cx.new(|cx| SearchCard::new(window, cx)),
        }
    }
}

impl Render for DownloaderPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx);
        div()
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
                    .child(self.search.clone()),
            )
    }
}

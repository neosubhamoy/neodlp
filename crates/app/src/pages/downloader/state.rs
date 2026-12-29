//! What the downloader page is about: the search, what it found and what is selected of it. It
//! outlives the window.

use crate::state::{AppState, Page, ToastKind};
use gpui_kit::{App, Context, SharedString, Task};
use neodlp_core::logic::media::Media;
use neodlp_core::logic::selection::{Choices, Selection, Summary};
use neodlp_core::logic::validate;
use std::rc::Rc;

/// What a search found, cheap to clone.
#[derive(Debug, Clone)]
pub struct Found {
    pub media: Rc<Media>,
    pub choices: Rc<Choices>,
}

/// The left panel's part of the width, for each kind of view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shares {
    pub video: f32,
    pub playlist: f32,
}

impl Default for Shares {
    fn default() -> Self {
        Self {
            video: 0.35,
            playlist: 0.45,
        }
    }
}

#[derive(Default)]
pub struct Downloader {
    url: String,
    /// An empty field is no mistake before anything was typed.
    edited: bool,
    /// Dropping it ignores what the search finds.
    searching: Option<Task<()>>,
    found: Option<Found>,
    selection: Selection,
    pub shares: Shares,
    starting: Option<Task<()>>,
}

impl Downloader {
    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn set_url(&mut self, url: &str, cx: &mut Context<Self>) {
        if self.url != url {
            self.url = url.into();
            self.edited = true;
            cx.notify();
        }
    }

    pub fn url_error(&self) -> Option<SharedString> {
        let error = validate::search_url(&self.url).err()?;
        self.edited.then(|| error.into())
    }

    pub fn is_searching(&self) -> bool {
        self.searching.is_some()
    }

    pub fn can_search(&self) -> bool {
        !self.is_searching() && validate::search_url(&self.url).is_ok()
    }

    pub fn found(&self) -> Option<&Found> {
        self.found.as_ref()
    }

    pub fn selection(&self) -> &Selection {
        &self.selection
    }

    /// Other playlist videos have other formats to choose from.
    pub fn select(&mut self, change: impl FnOnce(&mut Selection), cx: &mut Context<Self>) {
        let items = self.selection.playlist_items.clone();
        change(&mut self.selection);
        let now = &self.selection.playlist_items;
        if let Some(found) = self.found.as_mut().filter(|_| *now != items) {
            found.choices = Rc::new(Choices::new(&found.media, now));
        }
        cx.notify();
    }

    /// Adds or removes one video of the playlist.
    pub fn toggle_video(&mut self, position: u32, cx: &mut Context<Self>) {
        let mut items = self.selection.playlist_items.clone();
        match items.iter().position(|item| *item == position) {
            Some(index) => drop(items.remove(index)),
            None => items.push(position),
        }
        self.select(|selection| selection.choose_playlist_items(items), cx);
    }

    /// What the bottom bar says about the selection.
    pub fn summary(&self, cx: &App) -> Option<Summary> {
        let Found { media, choices } = self.found.as_ref()?;
        let settings = AppState::get(cx).settings;
        let settings = &settings.read(cx).values.downloads;
        Some(Summary::new(media, choices, &self.selection, settings))
    }

    pub fn is_starting(&self) -> bool {
        self.starting.is_some()
    }

    /// Starts downloading what is selected.
    pub fn start(&mut self, cx: &mut Context<Self>) {
        let summary = self.summary(cx).filter(|summary| summary.can_start);
        let Some((summary, found)) = summary.zip(self.found.as_ref()) else {
            return;
        };
        if self.is_starting() {
            return;
        }
        let params = summary.start_params(&found.media, &self.selection);
        let answer = AppState::get(cx).backend.start_download(params);
        self.starting = Some(cx.spawn(async move |this, cx| {
            let answer = answer.await;
            let _ = this.update(cx, |this, cx| {
                this.starting = None;
                let app = AppState::get(cx);
                if let Err(e) = answer {
                    log::error!("Could not start the download: {e}");
                    let text = "There was an error initiating the download.";
                    app.toast(ToastKind::Error, "Failed to Start Download", text, cx);
                } else if *app.page.read(cx) == Page::Downloader {
                    app.show_queue_after_start(cx);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub fn search(&mut self, cx: &mut Context<Self>) {
        let Ok(url) = validate::search_url(&self.url) else {
            return;
        };
        if self.is_searching() {
            return;
        }
        self.found = None;
        self.selection = Selection::default();
        let answer = AppState::get(cx).backend.fetch_metadata(&url);
        self.searching = Some(cx.spawn(async move |this, cx| {
            let answer = answer.await;
            let _ = this.update(cx, |this, cx| this.finish_search(answer, cx));
        }));
        cx.notify();
    }

    /// Shows a video that is known already, as if it had been searched for.
    pub fn show(&mut self, found: Found, selection: Selection, cx: &mut Context<Self>) {
        self.cancel_search(cx);
        self.url = found.media.webpage_url.clone().unwrap_or_default();
        self.edited = true;
        self.found = Some(found);
        self.selection = selection;
        cx.notify();
    }

    fn finish_search(&mut self, answer: Result<Media, String>, cx: &mut Context<Self>) {
        self.searching = None;
        match answer {
            Ok(media) if media.has_results() => {
                let choices = Choices::new(&media, &self.selection.playlist_items);
                self.found = Some(Found {
                    media: Rc::new(media),
                    choices: Rc::new(choices),
                });
            }
            // Core has logged what went wrong.
            _ => {
                AppState::get(cx).toast(
                    ToastKind::Error,
                    "Oops! No results found",
                    "The provided URL does not contain any downloadable content or you are not \
                     connected to the internet. Please check the URL, your network connection \
                     and try again.",
                    cx,
                );
            }
        }
        cx.notify();
    }

    pub fn cancel_search(&mut self, cx: &mut Context<Self>) {
        if self.searching.take().is_some() {
            AppState::get(cx).backend.cancel_metadata_fetch();
            cx.notify();
        }
    }

    /// Searches for a URL that comes from elsewhere, such as the browser extension.
    pub fn request(&mut self, url: &str, cx: &mut Context<Self>) {
        let app = AppState::get(cx);
        if self.is_searching() {
            let text = "There's a search in progress, Please try again later.";
            app.toast(ToastKind::Info, "Search in progress", text, cx);
            return;
        }
        self.set_url(url, cx);
        if self.can_search() {
            self.search(cx);
        } else {
            let text = "The provided URL is not valid.";
            app.toast(ToastKind::Error, "Invalid URL", text, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Loaded;
    use crate::state::Environment;
    use crate::testing::{FakeBackend, playlist, video};
    use futures::channel::oneshot;
    use gpui_kit::{Entity, TestAppContext};
    use std::rc::Rc;

    const URL: &str = "https://example.com/v";

    fn downloader(cx: &mut TestAppContext) -> (Entity<Downloader>, AppState, Rc<FakeBackend>) {
        let backend = FakeBackend::new(Loaded::default());
        let app = cx.update(|cx| AppState::install(backend.clone(), Environment::test(), cx));
        (app.downloader.clone(), app, backend)
    }

    fn toasts(app: &AppState, cx: &mut TestAppContext) -> Vec<String> {
        app.toasts.read_with(cx, |toasts, _| {
            toasts.iter().map(|toast| toast.title.to_string()).collect()
        })
    }

    #[gpui_kit::test]
    fn errors_are_only_shown_after_an_edit(cx: &mut TestAppContext) {
        let (downloader, _, backend) = downloader(cx);
        downloader.update(cx, |downloader, cx| {
            assert_eq!(downloader.url_error(), None);
            assert!(!downloader.can_search());
            downloader.set_url("nonsense", cx);
            assert_eq!(
                downloader.url_error().as_deref(),
                Some("Invalid URL format")
            );
            assert!(!downloader.can_search());
            downloader.search(cx);
            downloader.set_url("", cx);
            assert_eq!(downloader.url_error().as_deref(), Some("URL is required"));
            downloader.set_url(URL, cx);
            assert_eq!(downloader.url_error(), None);
            assert!(downloader.can_search());
        });
        cx.run_until_parked();
        assert!(backend.calls().is_empty(), "invalid URLs are not searched");
    }

    #[gpui_kit::test]
    fn a_search_starts_the_selection_over_and_shows_what_it_found(cx: &mut TestAppContext) {
        let (downloader, app, backend) = downloader(cx);
        *backend.metadata.borrow_mut() = Ok(video());
        downloader.update(cx, |downloader, cx| {
            downloader.select(|selection| selection.choose_format("137"), cx);
            downloader.set_url(&format!(" {URL} "), cx);
            downloader.search(cx);
            assert!(downloader.is_searching());
            assert!(!downloader.can_search());
            assert_eq!(downloader.selection.format, "best");
        });
        cx.run_until_parked();
        downloader.read_with(cx, |downloader, _| {
            assert!(!downloader.is_searching());
            let found = downloader.found().unwrap();
            assert_eq!(found.media.title.as_deref(), Some("A video"));
            assert_eq!(found.choices.audio.len(), 2);
        });
        assert_eq!(backend.calls(), [format!("fetch_metadata {URL}")]);
        assert!(toasts(&app, cx).is_empty());
    }

    #[gpui_kit::test]
    fn a_playlist_starts_with_its_first_video(cx: &mut TestAppContext) {
        let (downloader, _, backend) = downloader(cx);
        *backend.metadata.borrow_mut() = Ok(playlist(3));
        downloader.update(cx, |downloader, cx| downloader.request(URL, cx));
        cx.run_until_parked();
        downloader.read_with(cx, |downloader, _| {
            assert_eq!(downloader.found().unwrap().media.entries.len(), 3);
            assert_eq!(downloader.selection.playlist_items, [1]);
        });
    }

    #[gpui_kit::test]
    fn the_formats_are_those_of_the_selected_videos(cx: &mut TestAppContext) {
        let (downloader, _, backend) = downloader(cx);
        let mut list = playlist(3);
        // The second one lacks a format.
        list.entries[1].as_mut().unwrap().formats.remove(0);
        *backend.metadata.borrow_mut() = Ok(list);
        downloader.update(cx, |downloader, cx| downloader.request(URL, cx));
        cx.run_until_parked();
        downloader.update(cx, |downloader, cx| {
            let audio = |downloader: &Downloader| downloader.found().unwrap().choices.audio.len();
            assert_eq!(audio(downloader), 2);
            downloader.select(|selection| selection.choose_format("140"), cx);
            downloader.toggle_video(2, cx);
            assert_eq!(audio(downloader), 1);
            assert_eq!(downloader.selection().format, "best", "starts over");
            assert_eq!(downloader.selection().playlist_items, [1, 2]);
            downloader.toggle_video(2, cx);
            downloader.toggle_video(1, cx);
            assert_eq!(
                downloader.selection().playlist_items,
                [1],
                "one has to stay"
            );
            assert_eq!(audio(downloader), 2);
        });
    }

    #[gpui_kit::test]
    fn finding_nothing_is_reported(cx: &mut TestAppContext) {
        let (downloader, app, backend) = downloader(cx);
        for (count, answer) in [Ok(Media::default()), Err("offline".into())]
            .into_iter()
            .enumerate()
        {
            *backend.metadata.borrow_mut() = answer;
            downloader.update(cx, |downloader, cx| {
                downloader.set_url(URL, cx);
                downloader.search(cx);
            });
            cx.run_until_parked();
            downloader.read_with(cx, |downloader, _| {
                assert!(!downloader.is_searching() && downloader.found().is_none());
            });
            assert_eq!(toasts(&app, cx), vec!["Oops! No results found"; count + 1]);
        }
    }

    #[gpui_kit::test]
    fn a_cancelled_search_changes_nothing_when_it_ends(cx: &mut TestAppContext) {
        let (downloader, app, backend) = downloader(cx);
        let (finish, hold) = oneshot::channel();
        *backend.hold_metadata.borrow_mut() = Some(hold);
        *backend.metadata.borrow_mut() = Ok(video());
        downloader.update(cx, |downloader, cx| {
            downloader.set_url(URL, cx);
            downloader.search(cx);
        });
        cx.run_until_parked();
        downloader.update(cx, |downloader, cx| {
            downloader.cancel_search(cx);
            assert!(!downloader.is_searching());
        });
        let _ = finish.send(());
        cx.run_until_parked();
        downloader.read_with(cx, |downloader, _| assert!(downloader.found().is_none()));
        assert!(toasts(&app, cx).is_empty());
        assert_eq!(backend.calls().last().unwrap(), "cancel_metadata_fetch");
    }

    #[gpui_kit::test]
    fn a_requested_search_runs_unless_it_is_invalid_or_another_one_does(cx: &mut TestAppContext) {
        let (downloader, app, backend) = downloader(cx);
        let (_finish, hold) = oneshot::channel();
        *backend.hold_metadata.borrow_mut() = Some(hold);
        downloader.update(cx, |downloader, cx| downloader.request("nonsense", cx));
        assert_eq!(toasts(&app, cx), ["Invalid URL"]);
        assert!(backend.calls().is_empty());

        downloader.update(cx, |downloader, cx| downloader.request(URL, cx));
        downloader.update(cx, |downloader, cx| {
            assert!(downloader.is_searching());
            downloader.request("https://example.com/other", cx);
            assert_eq!(downloader.url(), URL);
        });
        assert_eq!(toasts(&app, cx), ["Invalid URL", "Search in progress"]);
        assert_eq!(backend.calls(), [format!("fetch_metadata {URL}")]);
    }
}

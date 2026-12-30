//! News from the website, shown on the downloader page until the user closes it. Nothing is asked
//! for before the user has seen the dialog of the first start.

use crate::lifecycle::{now_ms, save_kv};
use crate::state::AppState;
use gpui_kit::{App, Task};
use neodlp_core::announcements::Announcement;
use std::collections::HashSet;
use std::time::Duration;

const REFRESH: Duration = Duration::from_secs(6 * 60 * 60);
const RETRY: Duration = Duration::from_secs(60 * 60);

#[derive(Default)]
pub struct News {
    /// Newest first.
    announcements: Vec<Announcement>,
    /// Those closed since the start, which may not be saved yet.
    closed: HashSet<String>,
    refreshing: Option<Task<()>>,
}

/// The newest one that the user hasn't closed.
pub fn latest(cx: &App) -> Option<Announcement> {
    let app = AppState::get(cx);
    let news = app.news.read(cx);
    let saved = &app.settings.read(cx).kv.closed_announcements;
    let now = now_ms();
    let mut open = news
        .announcements
        .iter()
        .filter(|it| !it.is_over(now) && !news.closed.contains(&it.id) && !saved.contains(&it.id));
    open.next().cloned()
}

pub fn close(id: String, cx: &mut App) {
    let app = AppState::get(cx);
    app.news.update(cx, |news, cx| {
        news.closed.insert(id.clone());
        cx.notify();
    });
    cx.spawn(async move |cx| {
        if let Err(e) = save_kv(&app, move |kv| kv.close_announcement(&id), cx).await {
            log::error!("Could not remember that the announcement was closed: {e}");
        }
    })
    .detach();
}

/// Starts asking for announcements, as soon as that is allowed.
pub fn follow_settings(cx: &mut App) {
    let app = AppState::get(cx);
    if !app.settings.read(cx).may_ask_website() || app.news.read(cx).refreshing.is_some() {
        return;
    }
    app.news.update(cx, |news, cx| {
        news.refreshing = Some(cx.spawn(async move |news, cx| {
            loop {
                let asked = cx.update(|cx| AppState::get(cx).backend.announcements());
                let wait = match asked.await {
                    Ok(announcements) => {
                        let shown = news.update(cx, |news, cx| {
                            news.announcements = announcements;
                            cx.notify();
                        });
                        if shown.is_err() {
                            return;
                        }
                        REFRESH
                    }
                    Err(e) => {
                        log::debug!("Could not load announcements: {e}");
                        RETRY
                    }
                };
                cx.background_executor().timer(wait).await;
            }
        }));
    });
}

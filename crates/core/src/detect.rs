//! What the browser extension asks about while the user looks at a page with a player, and other
//! programs through the integrations. Results are kept for a while, so that choosing a quality
//! needs no second search.

use crate::logic::media::{Media, MediaKind};
use serde_json::Value;
use std::collections::VecDeque;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;

/// A page rarely has more players, and each lookup is a process of its own.
const AT_ONCE: usize = 2;
/// One result can take several MB.
const KEPT: usize = 20;
const VALID: Duration = Duration::from_secs(60 * 60);
/// A page without a video may get one, or the connection may come back.
const FAILURE_VALID: Duration = Duration::from_secs(60);

const NOTHING: &str = "There is no video to download on this page";
const NO_RESULTS: &str = "Nothing to download was found there";

/// A page's video, as yt-dlp describes it.
#[derive(Debug, Clone)]
pub struct Detected {
    pub id: String,
    pub media: Media,
    pub json: Arc<Value>,
}

struct Entry {
    url: String,
    time: Instant,
    result: Result<Detected, String>,
}

impl Entry {
    fn is_valid(&self) -> bool {
        self.time.elapsed() < if self.result.is_ok() { VALID } else { FAILURE_VALID }
    }
}

pub struct Detector {
    entries: Mutex<VecDeque<Entry>>,
    turns: Semaphore,
    playlists: bool,
}

impl Default for Detector {
    fn default() -> Self {
        Self {
            entries: Mutex::default(),
            turns: Semaphore::new(AT_ONCE),
            playlists: false,
        }
    }
}

impl Detector {
    /// Also accepts playlists.
    pub fn for_everything() -> Self {
        Self {
            playlists: true,
            ..Self::default()
        }
    }

    /// `fetch` gets yt-dlp's JSON; it only runs if the answer isn't known.
    pub async fn detect<F: Future<Output = Result<Value, String>>>(
        &self,
        url: &str,
        fetch: impl FnOnce() -> F,
    ) -> Result<Detected, String> {
        if let Some(known) = self.known(url) {
            return known;
        }
        let _turn = self.turns.acquire().await.map_err(|e| e.to_string())?;
        // It may have been found while this one waited.
        if let Some(known) = self.known(url) {
            return known;
        }
        let result = fetch().await.and_then(|json| {
            let media = Media::from_json(&json);
            // Which video of a list is playing can't be told.
            if !self.playlists && media.kind != MediaKind::Video {
                return Err(NOTHING.into());
            }
            if !media.has_results() {
                return Err(if self.playlists { NO_RESULTS } else { NOTHING }.into());
            }
            Ok(Detected {
                id: ulid::Ulid::generate().to_string(),
                media,
                json: Arc::new(json),
            })
        });
        let mut entries = self.entries.lock().unwrap();
        entries.retain(|entry| entry.url != url && entry.is_valid());
        entries.push_back(Entry { url: url.into(), time: Instant::now(), result: result.clone() });
        while entries.len() > KEPT {
            entries.pop_front();
        }
        result
    }

    /// A result that [`detect`](Self::detect) returned not long ago.
    pub fn get(&self, id: &str) -> Option<Detected> {
        let entries = self.entries.lock().unwrap();
        let mut found = entries.iter().filter(|entry| entry.is_valid()).filter_map(|entry| entry.result.as_ref().ok());
        found.find(|detected| detected.id == id).cloned()
    }

    fn known(&self, url: &str) -> Option<Result<Detected, String>> {
        let entries = self.entries.lock().unwrap();
        entries.iter().find(|entry| entry.url == url && entry.is_valid()).map(|entry| entry.result.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::Cell;

    fn video(id: &str) -> Value {
        json!({"_type": "video", "id": id, "formats": [{"format_id": "18"}]})
    }

    #[tokio::test]
    async fn a_page_is_only_looked_up_once_and_its_video_can_be_chosen_later() {
        let detector = Detector::default();
        let fetched = Cell::new(0);
        let fetch = || async {
            fetched.set(fetched.get() + 1);
            Ok(video("a"))
        };
        let first = detector.detect("https://x/a", fetch).await.unwrap();
        let again = detector.detect("https://x/a", fetch).await.unwrap();
        assert_eq!((fetched.get(), &first.id), (1, &again.id));
        let chosen = detector.get(&first.id).unwrap();
        assert_eq!(chosen.media.id.as_deref(), Some("a"));
        assert_eq!(chosen.json["id"], "a");
        assert!(detector.get("other").is_none());
    }

    #[tokio::test]
    async fn other_programs_can_also_look_up_playlists() {
        let detector = Detector::for_everything();
        let list = json!({"_type": "playlist", "entries": [video("a"), video("b")]});
        let found = detector
            .detect("https://x/list", || async { Ok(list) })
            .await
            .unwrap();
        assert_eq!(
            (found.media.kind, found.media.entries.len()),
            (MediaKind::Playlist, 2)
        );
        let empty = json!({"_type": "playlist", "entries": []});
        assert!(detector
            .detect("https://x/none", || async { Ok(empty) })
            .await
            .is_err());
    }

    #[tokio::test]
    async fn pages_without_one_video_are_not_offered() {
        let detector = Detector::default();
        let list = json!({"_type": "playlist", "entries": [video("a")]});
        for (url, answer) in [
            ("https://x/list", Ok(list)),
            ("https://x/empty", Ok(json!({"_type": "video", "formats": []}))),
            ("https://x/none", Err("yt-dlp failed".to_string())),
        ] {
            assert!(detector.detect(url, || async { answer }).await.is_err(), "{url}");
            let again = detector.detect(url, || async { panic!("{url} was looked up again") }).await;
            assert!(again.is_err());
        }
    }

    #[tokio::test]
    async fn old_results_make_room() {
        let detector = Detector::default();
        let mut ids = Vec::new();
        for n in 0..=KEPT {
            let found = detector.detect(&format!("https://x/{n}"), || async { Ok(video("a")) }).await;
            ids.push(found.unwrap().id);
        }
        assert!(detector.get(&ids[0]).is_none());
        assert!(detector.get(&ids[1]).is_some());
    }

    #[tokio::test]
    async fn only_a_few_run_at_once() {
        let detector = Arc::new(Detector::default());
        let running = Arc::new(Mutex::new((0, 0)));
        let tasks: Vec<_> = (0..6)
            .map(|n| {
                let (detector, running) = (detector.clone(), running.clone());
                tokio::spawn(async move {
                    let fetch = || async {
                        {
                            let mut now = running.lock().unwrap();
                            now.0 += 1;
                            now.1 = now.1.max(now.0);
                        }
                        tokio::time::sleep(Duration::from_millis(10)).await;
                        running.lock().unwrap().0 -= 1;
                        Ok(video("a"))
                    };
                    detector.detect(&format!("https://x/{n}"), fetch).await.unwrap();
                })
            })
            .collect();
        for task in tasks {
            task.await.unwrap();
        }
        assert_eq!(running.lock().unwrap().1, AT_ONCE);
    }
}

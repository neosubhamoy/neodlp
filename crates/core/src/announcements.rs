//! News from NeoDLP's website, for `crates/app` only. The app only asks for them and tells nothing.

use crate::website::Api;
use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Info,
    Success,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Announcement {
    pub id: String,
    pub level: Level,
    pub title: String,
    pub message: String,
    /// Where to read more.
    pub url: Option<String>,
    /// In milliseconds since 1970.
    ends_at: Option<i64>,
}

impl Announcement {
    pub fn is_over(&self, now: i64) -> bool {
        self.ends_at.is_some_and(|end| end <= now)
    }

    fn is_usable(&self) -> bool {
        // The link goes to the browser.
        !self.title.is_empty() && self.url.as_ref().is_none_or(|url| url.starts_with("https://"))
    }
}

#[derive(Clone)]
pub struct Announcements(Api);

impl Default for Announcements {
    fn default() -> Self {
        Self(Api::new("/api/announcements"))
    }
}

impl Announcements {
    /// Newest first. Skips what this version doesn't understand.
    pub async fn fetch(&self) -> Result<Vec<Announcement>, String> {
        let items = self.0.items().await?.into_iter();
        let announcements = items.filter_map(|item| Announcement::deserialize(item).ok());
        Ok(announcements.filter(Announcement::is_usable).collect())
    }
}

/// For tests of the app.
pub fn example(id: &str, ends_at: Option<i64>) -> Announcement {
    Announcement {
        id: id.into(),
        level: Level::Info,
        title: format!("Title {id}"),
        message: "Message".into(),
        url: Some(format!("https://example.com/{id}")),
        ends_at,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::website::testing::serve;
    use serde_json::{json, Value};

    #[tokio::test]
    async fn announcements_are_read_and_unusable_ones_skipped() {
        // What the website sends, see `website/src/lib/announcements/store.ts`.
        let item = |id: &str, key: &str, value: Value| {
            let mut item = json!({
                "id": id, "level": "warning", "title": "Hello", "message": "World",
                "url": "https://example.com/", "ends_at": 500,
            });
            item[key] = value;
            item
        };
        let items = json!({ "items": [
            item("a", "url", Value::Null),
            item("bad", "url", "file:///etc/passwd".into()),
            item("bad", "url", "http://example.com".into()),
            item("bad", "level", "a new one".into()),
            item("bad", "title", "".into()),
            { "id": "bad" },
            item("b", "ends_at", Value::Null),
        ]});
        let (api, mut requests) = serve("/api/announcements", "200 OK", items.to_string()).await;
        let found = Announcements(api).fetch().await.unwrap();
        assert_eq!(found.iter().map(|it| it.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!((found[0].level, found[0].url.as_deref()), (Level::Warning, None));
        assert!(!found[0].is_over(499) && found[0].is_over(500) && !found[1].is_over(i64::MAX));
        let request = requests.recv().await.unwrap().to_lowercase();
        assert!(request.starts_with("get /api/announcements http") && !request.contains("user-agent"), "{request}");
    }
}

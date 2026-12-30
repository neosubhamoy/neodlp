//! Sponsored content from NeoDLP's website, for `crates/app` only. It is only asked for while the
//! user allows it, and what is reported back is that something was shown or clicked, not by whom.

use crate::website::Api;
use serde::Deserialize;
use serde_json::json;

/// A place in the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Slot {
    /// A banner below the search.
    Downloader,
    /// A card above the proxy settings.
    Proxy,
    /// A card above those of the MCP server.
    Mcp,
}

impl Slot {
    pub const ALL: [Self; 3] = [Self::Downloader, Self::Proxy, Self::Mcp];

    /// Its name on the website.
    pub fn name(self) -> &'static str {
        match self {
            Self::Downloader => "downloader",
            Self::Proxy => "proxy",
            Self::Mcp => "mcp",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Impression,
    Click,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Placement {
    pub id: String,
    slots: Vec<String>,
    pub title: String,
    pub description: String,
    pub url: String,
    pub image: String,
    /// In milliseconds since 1970.
    ends_at: Option<i64>,
}

impl Placement {
    pub fn is_over(&self, now: i64) -> bool {
        self.ends_at.is_some_and(|end| end <= now)
    }

    fn is_usable(&self, api: &Api) -> bool {
        // The link goes to the browser, and the picture is loaded like the list itself.
        !self.title.is_empty()
            && self.url.starts_with("https://")
            && (self.image.starts_with("https://") || api.is_test_server(&self.image))
    }
}

/// One of the placements for a slot. `random` decides which, if there are several.
pub fn pick(placements: &[Placement], slot: Slot, now: i64, random: u64) -> Option<&Placement> {
    let fitting: Vec<_> = placements
        .iter()
        .filter(|placement| !placement.is_over(now) && placement.slots.iter().any(|name| name == slot.name()))
        .collect();
    let index = random.checked_rem(fitting.len() as u64)?;
    fitting.get(index as usize).copied()
}

#[derive(Clone)]
pub struct Sponsored(Api);

impl Default for Sponsored {
    fn default() -> Self {
        Self(Api::new("/api/sponsored"))
    }
}

impl Sponsored {
    /// Skips what this version doesn't understand.
    pub async fn fetch(&self) -> Result<Vec<Placement>, String> {
        let items = self.0.items().await?.into_iter();
        let placements = items.filter_map(|item| Placement::deserialize(item).ok());
        Ok(placements.filter(|placement| placement.is_usable(&self.0)).collect())
    }

    pub async fn report(&self, id: &str, slot: Slot, event: Event) -> Result<(), String> {
        let event = match event {
            Event::Impression => "impression",
            Event::Click => "click",
        };
        self.0.post("/events", &json!({ "id": id, "slot": slot.name(), "event": event })).await
    }
}

/// For tests of the app.
pub fn example(id: &str, slots: &[Slot]) -> Placement {
    Placement {
        id: id.into(),
        slots: slots.iter().map(|slot| slot.name().into()).collect(),
        title: format!("Title {id}"),
        description: "Description".into(),
        url: format!("https://example.com/{id}"),
        image: format!("https://example.com/{id}.webp"),
        ends_at: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::website::testing::serve;
    use serde_json::Value;

    /// What the website sends, see `website/src/lib/sponsored/store.ts`.
    fn item(id: &str) -> Value {
        json!({
            "id": id, "kind": "card", "slots": ["proxy", "mcp"], "title": "Acme", "description": "Fast",
            "url": "https://example.com/", "image": "https://site/i.webp", "ends_at": 500,
        })
    }

    #[tokio::test]
    async fn placements_are_read_and_unusable_ones_skipped() {
        let changed = |key: &str, value: Value| {
            let mut item = item("bad");
            item[key] = value;
            item
        };
        let items = json!({ "items": [
            item("a"),
            changed("url", "http://example.com".into()),
            changed("url", "file:///etc/passwd".into()),
            changed("image", "http://example.com/i.webp".into()),
            changed("title", "".into()),
            changed("slots", 5.into()),
            { "id": "incomplete" },
            changed("slots", json!(["a new one"])),
        ]});
        let (api, mut requests) = serve("/api/sponsored", "200 OK", items.to_string()).await;
        let found = Sponsored(api).fetch().await.unwrap();
        assert_eq!(found.iter().map(|it| it.id.as_str()).collect::<Vec<_>>(), ["a", "bad"]);
        assert_eq!((found[0].title.as_str(), found[0].ends_at), ("Acme", Some(500)));
        assert!(Slot::ALL.iter().all(|slot| pick(&found[1..], *slot, 0, 0).is_none()));
        assert!(requests.recv().await.unwrap().starts_with("GET /api/sponsored HTTP"));
    }

    #[tokio::test]
    async fn only_the_event_is_reported() {
        let (api, mut requests) = serve("/api/sponsored", "204 No Content", String::new()).await;
        Sponsored(api).report("a", Slot::Mcp, Event::Click).await.unwrap();
        let request = requests.recv().await.unwrap();
        assert!(request.starts_with("POST /api/sponsored/events HTTP"));
        let (head, body) = request.split_once("\r\n\r\n").unwrap();
        assert_eq!(serde_json::from_str::<Value>(body).unwrap(), json!({ "id": "a", "slot": "mcp", "event": "click" }));
        assert!(!head.to_lowercase().contains("user-agent"), "{head}");
    }

    #[test]
    fn a_slot_gets_one_that_fits_and_is_not_over() {
        let mut over = example("over", &[Slot::Proxy]);
        over.ends_at = Some(100);
        let all = [example("a", &[Slot::Proxy]), over, example("b", &[Slot::Proxy, Slot::Mcp])];
        let id = |slot, now, random| pick(&all, slot, now, random).map(|it| it.id.as_str());
        assert_eq!([0, 1, 2, 3].map(|random| id(Slot::Proxy, 99, random)), [Some("a"), Some("over"), Some("b"), Some("a")]);
        assert_eq!([0, 1, 2].map(|random| id(Slot::Proxy, 100, random)), [Some("a"), Some("b"), Some("a")]);
        assert_eq!((id(Slot::Mcp, 0, 7), id(Slot::Downloader, 0, 7)), (Some("b"), None));
    }
}

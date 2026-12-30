//! Values the app remembers that aren't settings, and that a settings reset keeps.

use crate::logic::library::View;
use crate::stored::{Store, Table};
use crate::tools::ytdlp::Platform;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

/// Field names are the keys in the database.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KvPairs {
    /// In milliseconds since 1970.
    pub ytdlp_update_last_check: Option<i64>,
    pub macos_registered_version: Option<String>,
    pub linux_registered_version: Option<String>,
    pub completed_view: View,
    /// Whether the user has confirmed what is shown at the first start.
    pub disclaimer_accepted: bool,
    /// The ids of the announcements that the user has closed, oldest first.
    pub closed_announcements: Vec<String>,
    /// The day this app was last counted as an active user, see `activity.rs`.
    pub last_counted: Option<String>,
}

/// How many closed announcements are remembered.
const MAX_CLOSED: usize = 100;

impl KvPairs {
    pub fn close_announcement(&mut self, id: &str) {
        self.closed_announcements.retain(|closed| closed != id);
        self.closed_announcements.push(id.into());
        let surplus = self.closed_announcements.len().saturating_sub(MAX_CLOSED);
        self.closed_announcements.drain(..surplus);
    }

    /// The app version that last put its integration files in place. The Windows installer does
    /// that itself.
    pub fn registered_version(&self, platform: Platform) -> Option<&str> {
        match platform {
            Platform::Windows => None,
            Platform::MacOs => self.macos_registered_version.as_deref(),
            Platform::Linux => self.linux_registered_version.as_deref(),
        }
    }

    pub fn set_registered_version(&mut self, platform: Platform, version: &str) {
        match platform {
            Platform::Windows => {}
            Platform::MacOs => self.macos_registered_version = Some(version.into()),
            Platform::Linux => self.linux_registered_version = Some(version.into()),
        }
    }
}

pub fn store(pool: SqlitePool) -> Store<KvPairs> {
    Store::new(pool, Table::KvPairs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::downloader::repo::testing::memory_pool;

    #[tokio::test]
    async fn values_of_earlier_versions_are_read() {
        let pool = memory_pool().await;
        for (key, value) in [
            ("ytdlp_update_last_check", r#"{"value":1766500000000}"#),
            ("linux_registered_version", r#"{"value":"0.4.5"}"#),
            ("macos_registered_version", r#"{"value":null}"#),
        ] {
            sqlx::query("INSERT INTO kv_store (key, value) VALUES (?1, ?2)").bind(key).bind(value).execute(&pool).await.unwrap();
        }
        let kv = store(pool).load().await.unwrap();
        assert_eq!(kv.ytdlp_update_last_check, Some(1_766_500_000_000));
        assert_eq!(kv.registered_version(Platform::Linux), Some("0.4.5"));
        assert_eq!(kv.registered_version(Platform::MacOs), None);
        assert_eq!(kv.registered_version(Platform::Windows), None);
    }

    #[tokio::test]
    async fn completed_downloads_are_a_list_until_the_user_wants_cards() {
        let store = store(memory_pool().await);
        assert_eq!(store.load().await.unwrap().completed_view, View::List);
        store.update(|kv| kv.completed_view = View::Cards).await.unwrap();
        assert_eq!(store.load().await.unwrap().completed_view, View::Cards);
    }

    #[tokio::test]
    async fn the_last_closed_announcements_are_remembered() {
        let store = store(memory_pool().await);
        store.update(|kv| (0..=MAX_CLOSED).for_each(|id| kv.close_announcement(&id.to_string()))).await.unwrap();
        store.update(|kv| kv.close_announcement("1")).await.unwrap();
        let closed = store.load().await.unwrap().closed_announcements;
        assert_eq!((closed.len(), closed[0].as_str(), closed[MAX_CLOSED - 1].as_str()), (MAX_CLOSED, "2", "1"));
    }

    #[tokio::test]
    async fn the_registered_version_is_kept_per_platform() {
        let store = store(memory_pool().await);
        store.update(|kv| kv.set_registered_version(Platform::MacOs, "1.0.0")).await.unwrap();
        store.update(|kv| kv.set_registered_version(Platform::Windows, "1.0.0")).await.unwrap();
        let kv = store.load().await.unwrap();
        assert_eq!(kv, KvPairs { macos_registered_version: Some("1.0.0".into()), ..Default::default() });
    }
}

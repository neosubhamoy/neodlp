//! Values stored one per row as `{"value": <v>}`: the `settings` and `kv_store` tables. The format
//! is shared with earlier versions of the app.

use serde::{de::DeserializeOwned, Serialize};
use serde_json::{Map, Value};
use sqlx::{SqliteExecutor, SqlitePool};
use std::marker::PhantomData;

type Result<T> = std::result::Result<T, sqlx::Error>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Table {
    Settings,
    KvPairs,
}

impl Table {
    /// The query for this table; sqlx wants it to be `'static`.
    fn sql(self, settings: &'static str, kv_pairs: &'static str) -> &'static str {
        match self {
            Table::Settings => settings,
            Table::KvPairs => kv_pairs,
        }
    }

    /// Every readable row. Others are skipped, so one corrupt value can't take the rest with it.
    pub(crate) async fn read(self, db: impl SqliteExecutor<'_>) -> Result<Map<String, Value>> {
        let sql = self.sql("SELECT key, value FROM settings", "SELECT key, value FROM kv_store");
        let rows: Vec<(String, String)> = sqlx::query_as(sql).fetch_all(db).await?;
        let mut stored = Map::new();
        for (key, raw) in rows {
            match serde_json::from_str::<Value>(&raw) {
                Ok(mut wrapper) => {
                    if let Some(value) = wrapper.get_mut("value") {
                        stored.insert(key, value.take());
                    }
                }
                Err(e) => log::warn!("Ignoring unreadable value of '{key}': {e}"),
            }
        }
        Ok(stored)
    }

    async fn write(self, db: impl SqliteExecutor<'_>, key: &str, value: &Value) -> Result<()> {
        let sql = self.sql(
            "INSERT INTO settings (key, value) VALUES (?1, json_object('value', json(?2)))
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            "INSERT INTO kv_store (key, value) VALUES (?1, json_object('value', json(?2)))
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        );
        sqlx::query(sql).bind(key).bind(value.to_string()).execute(db).await?;
        Ok(())
    }
}

fn fields<T: Serialize>(value: &T) -> Map<String, Value> {
    match serde_json::to_value(value) {
        Ok(Value::Object(fields)) => fields,
        _ => Map::new(),
    }
}

/// Fills in stored values over the defaults. A value of the wrong type only loses its own key, and
/// unknown keys are ignored.
pub(crate) fn from_stored<T: Default + Serialize + DeserializeOwned>(stored: &Map<String, Value>) -> T {
    let mut merged = fields(&T::default());
    let mut result = T::default();
    for (key, value) in stored {
        let Some(default) = merged.get(key).cloned() else { continue };
        merged.insert(key.clone(), value.clone());
        match serde_json::from_value(Value::Object(merged.clone())) {
            Ok(accepted) => result = accepted,
            Err(e) => {
                log::warn!("Ignoring invalid value of '{key}': {e}");
                merged.insert(key.clone(), default);
            }
        }
    }
    result
}

/// Typed access to one of the tables.
pub struct Store<T> {
    pool: SqlitePool,
    table: Table,
    values: PhantomData<fn() -> T>,
}

impl<T> Clone for Store<T> {
    fn clone(&self) -> Self {
        Self { pool: self.pool.clone(), table: self.table, values: PhantomData }
    }
}

impl<T: Default + Serialize + DeserializeOwned> Store<T> {
    pub fn new(pool: SqlitePool, table: Table) -> Self {
        Self { pool, table, values: PhantomData }
    }

    pub async fn load(&self) -> Result<T> {
        Ok(from_stored(&self.table.read(&self.pool).await?))
    }

    /// Changes values and returns all of them. Only the ones that differ are written.
    pub async fn update(&self, change: impl FnOnce(&mut T) + Send) -> Result<T> {
        // Takes the write lock before reading, so that updates can't overwrite each other.
        let mut transaction = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let mut values: T = from_stored(&self.table.read(&mut *transaction).await?);
        let before = fields(&values);
        change(&mut values);
        for (key, value) in fields(&values) {
            if before.get(&key) != Some(&value) {
                self.table.write(&mut *transaction, &key, &value).await?;
            }
        }
        transaction.commit().await?;
        Ok(values)
    }

    /// Whether nothing was ever changed (or everything was reset).
    pub async fn is_empty(&self) -> Result<bool> {
        let sql = self.table.sql("SELECT COUNT(*) FROM settings", "SELECT COUNT(*) FROM kv_store");
        Ok(sqlx::query_scalar::<_, i64>(sql).fetch_one(&self.pool).await? == 0)
    }

    /// Back to the defaults.
    pub async fn reset(&self) -> Result<()> {
        let sql = self.table.sql("DELETE FROM settings", "DELETE FROM kv_store");
        sqlx::query(sql).execute(&self.pool).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::downloader::repo::testing::memory_pool;
    use serde::{Deserialize, Serialize};
    use serde_json::json;

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(default)]
    struct Sample {
        name: String,
        count: u32,
        tags: Vec<String>,
    }

    impl Default for Sample {
        fn default() -> Self {
            Self { name: "x".into(), count: 7, tags: Vec::new() }
        }
    }

    async fn store() -> (Store<Sample>, SqlitePool) {
        let pool = memory_pool().await;
        (Store::new(pool.clone(), Table::Settings), pool)
    }

    async fn insert(pool: &SqlitePool, key: &str, raw: &str) {
        sqlx::query("INSERT INTO settings (key, value) VALUES (?1, ?2)").bind(key).bind(raw).execute(pool).await.unwrap();
    }

    async fn rows(pool: &SqlitePool) -> Vec<(String, String)> {
        sqlx::query_as("SELECT key, value FROM settings ORDER BY key").fetch_all(pool).await.unwrap()
    }

    #[tokio::test]
    async fn an_empty_table_means_defaults() {
        let (store, _) = store().await;
        assert_eq!(store.load().await.unwrap(), Sample::default());
        assert!(store.is_empty().await.unwrap());
    }

    #[tokio::test]
    async fn bad_rows_only_lose_their_own_key() {
        let (store, pool) = store().await;
        insert(&pool, "name", r#"{"value":"日本"}"#).await;
        insert(&pool, "count", r#"{"value":"many"}"#).await;
        insert(&pool, "tags", "not json").await;
        insert(&pool, "from_the_future", r#"{"value":1}"#).await;
        assert_eq!(store.load().await.unwrap(), Sample { name: "日本".into(), ..Default::default() });
    }

    #[tokio::test]
    async fn only_changed_values_are_written_in_the_existing_format() {
        let (store, pool) = store().await;
        insert(&pool, "from_the_future", r#"{"value":1}"#).await;
        let updated = store.update(|s| { s.count = 9; s.name = "x".into() }).await.unwrap();
        assert_eq!(updated.count, 9);
        assert_eq!(rows(&pool).await, [
            ("count".into(), r#"{"value":9}"#.into()),
            ("from_the_future".into(), r#"{"value":1}"#.into()),
        ]);
        store.update(|s| s.tags = vec!["a\"b".into()]).await.unwrap();
        assert_eq!(store.load().await.unwrap(), Sample { count: 9, tags: vec!["a\"b".into()], ..Default::default() });
    }

    #[tokio::test]
    async fn a_value_can_go_back_to_its_default() {
        let (store, _) = store().await;
        store.update(|s| s.count = 9).await.unwrap();
        store.update(|s| s.count = 7).await.unwrap();
        assert_eq!(store.load().await.unwrap().count, 7);
    }

    #[tokio::test]
    async fn resetting_clears_the_table() {
        let (store, _) = store().await;
        store.update(|s| s.count = 9).await.unwrap();
        assert!(!store.is_empty().await.unwrap());
        store.reset().await.unwrap();
        assert!(store.is_empty().await.unwrap());
        assert_eq!(store.load().await.unwrap(), Sample::default());
    }

    #[tokio::test]
    async fn the_two_tables_are_separate() {
        let (settings, pool) = store().await;
        let kv: Store<Sample> = Store::new(pool, Table::KvPairs);
        settings.update(|s| s.count = 1).await.unwrap();
        kv.update(|s| s.count = 2).await.unwrap();
        settings.reset().await.unwrap();
        assert_eq!(kv.load().await.unwrap().count, 2);
    }

    /// Two updates at once must not undo each other.
    #[tokio::test]
    async fn concurrent_updates_are_both_kept() {
        let dir = tempfile::tempdir().unwrap();
        let store: Store<Sample> = Store::new(crate::app::open_database(dir.path()).await.unwrap(), Table::Settings);
        let add = |tag: String| {
            let store = store.clone();
            tokio::spawn(async move { store.update(|s| s.tags.push(tag)).await.unwrap() })
        };
        let tasks: Vec<_> = (0..20).map(|n| add(n.to_string())).collect();
        for task in tasks {
            task.await.unwrap();
        }
        assert_eq!(store.load().await.unwrap().tags.len(), 20);
    }

    #[test]
    fn whole_numbers_are_accepted_for_decimals() {
        #[derive(Default, Serialize, Deserialize)]
        #[serde(default)]
        struct Rate {
            rate: f64,
        }
        let stored = json!({"rate": 2048});
        assert_eq!(from_stored::<Rate>(stored.as_object().unwrap()).rate, 2048.0);
    }
}

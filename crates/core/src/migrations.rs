use sqlx::migrate::{MigrateError, Migration as SqlxMigration, MigrationType, Migrator};
use sqlx::{SqlSafeStr, SqlitePool};

/// One schema step. The SQL is checksummed when applied, so a released one can never be edited, not
/// even its whitespace.
#[derive(Debug, Clone)]
pub struct Migration {
    pub version: i64,
    pub description: &'static str,
    pub sql: &'static str,
}

/// Brings `pool`'s database up to the current schema. Those of 0.4.6 and older were
/// migrated by `tauri-plugin-sql`, so this records migrations exactly as it did (same table, checksums and
/// type).
pub async fn migrate(pool: &SqlitePool) -> Result<(), MigrateError> {
    let migrations = get_migrations()
        .into_iter()
        .map(|m| {
            SqlxMigration::new(
                m.version,
                m.description.into(),
                MigrationType::ReversibleUp,
                m.sql.into_sql_str(),
                false,
            )
        })
        .collect();
    Migrator::with_migrations(migrations).run(pool).await
}

pub fn get_migrations() -> Vec<Migration> {
    vec![Migration {
        version: 1,
        description: "create_initial_tables",
        sql: "
            CREATE TABLE IF NOT EXISTS video_info (
                id INTEGER PRIMARY KEY NOT NULL,
                video_id TEXT UNIQUE NOT NULL,
                title TEXT NOT NULL,
                url TEXT NOT NULL,
                host TEXT NOT NULL,
                thumbnail TEXT,
                channel TEXT,
                duration_string TEXT,
                release_date TEXT,
                view_count INTEGER,
                like_count INTEGER
            );
            CREATE TABLE IF NOT EXISTS playlist_info (
                id INTEGER PRIMARY KEY NOT NULL,
                playlist_id TEXT UNIQUE NOT NULL,
                playlist_title TEXT NOT NULL,
                playlist_url TEXT NOT NULL,
                playlist_n_entries INTEGER NOT NULL,
                playlist_channel TEXT
            );
            CREATE TABLE IF NOT EXISTS downloads (
                id INTEGER PRIMARY KEY NOT NULL,
                download_id TEXT UNIQUE NOT NULL,
                download_status TEXT NOT NULL,
                video_id TEXT NOT NULL,
                format_id TEXT NOT NULL,
                subtitle_id TEXT,
                queue_index INTEGER,
                playlist_id TEXT,
                playlist_index INTEGER,
                resolution TEXT,
                ext TEXT,
                abr REAL,
                vbr REAL,
                acodec TEXT,
                vcodec TEXT,
                dynamic_range TEXT,
                process_id INTEGER,
                status TEXT,
                progress REAL,
                total INTEGER,
                downloaded INTEGER,
                speed REAL,
                eta INTEGER,
                filepath TEXT,
                filetype TEXT,
                filesize INTEGER,
                FOREIGN KEY (video_id) REFERENCES video_info (video_id),
                FOREIGN KEY (playlist_id) REFERENCES playlist_info (playlist_id)
            );
            CREATE TABLE IF NOT EXISTS settings (
                id INTEGER PRIMARY KEY NOT NULL,
                key TEXT UNIQUE NOT NULL,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS kv_store (
                id INTEGER PRIMARY KEY NOT NULL,
                key TEXT UNIQUE NOT NULL,
                value TEXT NOT NULL
            );
            ",
    },
    Migration {
        version: 2,
        description: "add_columns_to_downloads",
        sql: "
            -- Create temporary table with all new columns
            CREATE TABLE downloads_temp (
                id INTEGER PRIMARY KEY NOT NULL,
                download_id TEXT UNIQUE NOT NULL,
                download_status TEXT NOT NULL,
                video_id TEXT NOT NULL,
                format_id TEXT NOT NULL,
                subtitle_id TEXT,
                queue_index INTEGER,
                playlist_id TEXT,
                playlist_index INTEGER,
                resolution TEXT,
                ext TEXT,
                abr REAL,
                vbr REAL,
                acodec TEXT,
                vcodec TEXT,
                dynamic_range TEXT,
                process_id INTEGER,
                status TEXT,
                progress REAL,
                total INTEGER,
                downloaded INTEGER,
                speed REAL,
                eta INTEGER,
                filepath TEXT,
                filetype TEXT,
                filesize INTEGER,
                output_format TEXT,
                embed_metadata INTEGER NOT NULL DEFAULT 0,
                embed_thumbnail INTEGER NOT NULL DEFAULT 0,
                sponsorblock_remove TEXT,
                sponsorblock_mark TEXT,
                use_aria2 INTEGER NOT NULL DEFAULT 0,
                custom_command TEXT,
                queue_config TEXT,
                created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                FOREIGN KEY (video_id) REFERENCES video_info (video_id),
                FOREIGN KEY (playlist_id) REFERENCES playlist_info (playlist_id)
            );

            -- Copy all data from original table to temporary table with default values for new columns
            INSERT INTO downloads_temp SELECT
                id, download_id, download_status, video_id, format_id, subtitle_id,
                queue_index, playlist_id, playlist_index, resolution, ext, abr, vbr,
                acodec, vcodec, dynamic_range, process_id, status, progress, total,
                downloaded, speed, eta, filepath, filetype, filesize,
                NULL, -- output_format
                0,    -- embed_metadata
                0,    -- embed_thumbnail
                NULL, -- sponsorblock_remove
                NULL, -- sponsorblock_mark
                0,    -- use_aria2
                NULL, -- custom_command
                NULL, -- queue_config
                CURRENT_TIMESTAMP, -- created_at
                CURRENT_TIMESTAMP  -- updated_at
            FROM downloads;

            -- Drop the original table
            DROP TABLE downloads;

            -- Rename temporary table to original name
            ALTER TABLE downloads_temp RENAME TO downloads;

            -- Create trigger for updating updated_at timestamp
            CREATE TRIGGER IF NOT EXISTS update_downloads_updated_at
                AFTER UPDATE ON downloads
                FOR EACH ROW
            BEGIN
                UPDATE downloads SET updated_at = CURRENT_TIMESTAMP WHERE id = NEW.id;
            END;
            ",
    },
    Migration {
        version: 3,
        description: "add_more_columns_and_indices_to_downloads",
        sql: "
            -- Create temporary table with all new columns
            CREATE TABLE downloads_temp (
                id INTEGER PRIMARY KEY NOT NULL,
                download_id TEXT UNIQUE NOT NULL,
                download_status TEXT NOT NULL,
                video_id TEXT NOT NULL,
                format_id TEXT NOT NULL,
                subtitle_id TEXT,
                queue_index INTEGER,
                playlist_id TEXT,
                playlist_indices TEXT,
                resolution TEXT,
                ext TEXT,
                abr REAL,
                vbr REAL,
                acodec TEXT,
                vcodec TEXT,
                dynamic_range TEXT,
                process_id INTEGER,
                status TEXT,
                item TEXT,
                progress REAL,
                total INTEGER,
                downloaded INTEGER,
                speed REAL,
                eta INTEGER,
                filepath TEXT,
                filetype TEXT,
                filesize INTEGER,
                output_format TEXT,
                embed_metadata INTEGER NOT NULL DEFAULT 0,
                embed_thumbnail INTEGER NOT NULL DEFAULT 0,
                square_crop_thumbnail INTEGER NOT NULL DEFAULT 0,
                sponsorblock_remove TEXT,
                sponsorblock_mark TEXT,
                use_aria2 INTEGER NOT NULL DEFAULT 0,
                custom_command TEXT,
                queue_config TEXT,
                created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                FOREIGN KEY (video_id) REFERENCES video_info (video_id),
                FOREIGN KEY (playlist_id) REFERENCES playlist_info (playlist_id)
            );

            -- Copy all data from original table to temporary table with default values for new columns
            INSERT INTO downloads_temp SELECT
                id, download_id, download_status, video_id, format_id, subtitle_id,
                queue_index, playlist_id,
                CAST(playlist_index AS TEXT),                                 -- Convert INTEGER playlist_index to TEXT playlist_indices
                resolution, ext, abr, vbr,
                acodec, vcodec, dynamic_range, process_id, status,
                CASE WHEN playlist_id IS NOT NULL THEN '1/1' ELSE NULL END,   -- item
                progress, total, downloaded, speed, eta,
                filepath, filetype, filesize,
                output_format, embed_metadata, embed_thumbnail,
                0,                                                            -- square_crop_thumbnail
                sponsorblock_remove, sponsorblock_mark, use_aria2,
                custom_command, queue_config, created_at, updated_at
            FROM downloads;

            -- Remove existing triggers
            DROP TRIGGER IF EXISTS update_downloads_updated_at;

            -- Drop the original table
            DROP TABLE downloads;

            -- Rename temporary table to original name
            ALTER TABLE downloads_temp RENAME TO downloads;

            -- Create trigger for updating updated_at timestamp
            CREATE TRIGGER IF NOT EXISTS update_downloads_updated_at
                AFTER UPDATE ON downloads
                FOR EACH ROW
            BEGIN
                UPDATE downloads SET updated_at = CURRENT_TIMESTAMP WHERE id = NEW.id;
            END;

            -- Add indexes to improve query performance
            CREATE INDEX IF NOT EXISTS idx_downloads_video_id ON downloads(video_id);
            CREATE INDEX IF NOT EXISTS idx_downloads_playlist_id ON downloads(playlist_id);
            CREATE INDEX IF NOT EXISTS idx_downloads_status_updated ON downloads(download_status, updated_at DESC);
            CREATE INDEX IF NOT EXISTS idx_downloads_id_desc ON downloads(id DESC);
        ",
    },
    Migration {
        version: 4,
        description: "add_trim_stamps_column_to_downloads",
        sql: "
            -- Create temporary table with all new columns
            CREATE TABLE downloads_temp (
                id INTEGER PRIMARY KEY NOT NULL,
                download_id TEXT UNIQUE NOT NULL,
                download_status TEXT NOT NULL,
                video_id TEXT NOT NULL,
                format_id TEXT NOT NULL,
                subtitle_id TEXT,
                queue_index INTEGER,
                playlist_id TEXT,
                playlist_indices TEXT,
                resolution TEXT,
                ext TEXT,
                abr REAL,
                vbr REAL,
                acodec TEXT,
                vcodec TEXT,
                dynamic_range TEXT,
                process_id INTEGER,
                status TEXT,
                item TEXT,
                progress REAL,
                total INTEGER,
                downloaded INTEGER,
                speed REAL,
                eta INTEGER,
                filepath TEXT,
                filetype TEXT,
                filesize INTEGER,
                output_format TEXT,
                embed_metadata INTEGER NOT NULL DEFAULT 0,
                embed_thumbnail INTEGER NOT NULL DEFAULT 0,
                square_crop_thumbnail INTEGER NOT NULL DEFAULT 0,
                sponsorblock_remove TEXT,
                sponsorblock_mark TEXT,
                use_aria2 INTEGER NOT NULL DEFAULT 0,
                custom_command TEXT,
                queue_config TEXT,
                trim_stamps TEXT,
                created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                FOREIGN KEY (video_id) REFERENCES video_info (video_id),
                FOREIGN KEY (playlist_id) REFERENCES playlist_info (playlist_id)
            );

            -- Copy all data from original table to temporary table with default values for new columns
            INSERT INTO downloads_temp SELECT
                id, download_id, download_status, video_id, format_id, subtitle_id,
                queue_index, playlist_id, playlist_indices,
                resolution, ext, abr, vbr,
                acodec, vcodec, dynamic_range, process_id, status, item,
                progress, total, downloaded, speed, eta,
                filepath, filetype, filesize,
                output_format, embed_metadata, embed_thumbnail,
                square_crop_thumbnail,
                sponsorblock_remove, sponsorblock_mark, use_aria2,
                custom_command, queue_config,
                NULL,                                                         -- trim_stamps
                created_at, updated_at
            FROM downloads;

            -- Remove existing indices
            DROP INDEX IF EXISTS idx_downloads_video_id;
            DROP INDEX IF EXISTS idx_downloads_playlist_id;
            DROP INDEX IF EXISTS idx_downloads_status_updated;
            DROP INDEX IF EXISTS idx_downloads_id_desc;

            -- Remove existing triggers
            DROP TRIGGER IF EXISTS update_downloads_updated_at;

            -- Drop the original table
            DROP TABLE downloads;

            -- Rename temporary table to original name
            ALTER TABLE downloads_temp RENAME TO downloads;

            -- Re-create triggers
            CREATE TRIGGER IF NOT EXISTS update_downloads_updated_at
                AFTER UPDATE ON downloads
                FOR EACH ROW
            BEGIN
                UPDATE downloads SET updated_at = CURRENT_TIMESTAMP WHERE id = NEW.id;
            END;

            -- Re-create indices
            CREATE INDEX IF NOT EXISTS idx_downloads_video_id ON downloads(video_id);
            CREATE INDEX IF NOT EXISTS idx_downloads_playlist_id ON downloads(playlist_id);
            CREATE INDEX IF NOT EXISTS idx_downloads_status_updated ON downloads(download_status, updated_at DESC);
            CREATE INDEX IF NOT EXISTS idx_downloads_id_desc ON downloads(id DESC);
        ",
    },
    Migration {
        version: 5,
        description: "add_error_and_timing_columns_to_downloads",
        // Purely additive (no table rebuild), so existing rows and indices are untouched.
        sql: "
            ALTER TABLE downloads ADD COLUMN error_message TEXT;
            ALTER TABLE downloads ADD COLUMN started_at TEXT;
            ALTER TABLE downloads ADD COLUMN completed_at TEXT;

            -- Queue lookups: next queued download by queue_index
            CREATE INDEX IF NOT EXISTS idx_downloads_status_queue ON downloads(download_status, queue_index);
        ",
    },
    Migration {
        version: 6,
        description: "add_always_reencode_video_column_to_downloads",
        // Whether the download was started with re-encoding, so a resume keeps it even if the
        // setting changed. NULL for rows written before this existed (resume follows the setting).
        sql: "
            ALTER TABLE downloads ADD COLUMN always_reencode_video INTEGER;
        ",
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::sqlite::SqlitePoolOptions;
    use sqlx::SqlitePool;

    /// Checksums stored in the databases of released versions (read from a real 0.4.5 install). A
    /// migration whose SQL no longer matches makes sqlx refuse to open an existing user's database,
    /// so never change these: add a new migration instead.
    const RELEASED: [(i64, &str, &str); 6] = [
        (1, "create_initial_tables", "3844A8D8209157475B7D15FA9099FE335EE190A4A1165BB874B820BE424F7369525B3A80D80A3A72AF7725B5A4CCB051"),
        (2, "add_columns_to_downloads", "6EDC42B5A2D5E6CD130B115DB842E07D0B2E584CFE997F1844AD43108C2B6CE9329486CB21052D9EADCC763FBDFD04EF"),
        (3, "add_more_columns_and_indices_to_downloads", "ACBC98CAF7DE470C0BA492ECC924A0D2F057C7BFF6F6CB15212D07C32547809F739C157E882E67097C3BB51EDA3D255B"),
        (4, "add_trim_stamps_column_to_downloads", "A697C17DA9B61958F2C8F53DCD8BE2606CDB9404817814C0A758EF1FB516935F82A0B192A7F3101069888C47167C5433"),
        (5, "add_error_and_timing_columns_to_downloads", "3C392FB46C07428E5084D3CD70E3D3060E9F9313E04B65291E05387BE5B8A0D2109D731416621F15FA45EB13F22F58F6"),
        (6, "add_always_reencode_video_column_to_downloads", "2554217305CF3ED9F9A10D80A9DF5DB0E73F9AFCF2D3E28B2A52AF324A40189AC83010760A6940225B70BAB7296ED99E"),
    ];

    async fn memory() -> SqlitePool {
        SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap()
    }

    /// A database as 0.4.5 left it: every released migration recorded by the SQL plugin.
    async fn released_database() -> SqlitePool {
        let pool = memory().await;
        sqlx::raw_sql(
            "CREATE TABLE _sqlx_migrations (
                version BIGINT PRIMARY KEY,
                description TEXT NOT NULL,
                installed_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
                success BOOLEAN NOT NULL,
                checksum BLOB NOT NULL,
                execution_time BIGINT NOT NULL
            );",
        )
        .execute(&pool)
        .await
        .unwrap();
        for (migration, (version, description, checksum)) in get_migrations().into_iter().zip(RELEASED) {
            sqlx::raw_sql(migration.sql).execute(&pool).await.unwrap();
            sqlx::query(
                "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time)
                 VALUES (?1, ?2, 1, unhex(?3), 1)",
            )
            .bind(version)
            .bind(description)
            .bind(checksum)
            .execute(&pool)
            .await
            .unwrap();
        }
        pool
    }

    async fn applied(pool: &SqlitePool) -> Vec<(i64, String, String)> {
        sqlx::query_as("SELECT version, description, hex(checksum) FROM _sqlx_migrations ORDER BY version")
            .fetch_all(pool)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn a_fresh_database_records_the_released_checksums() {
        let pool = memory().await;
        migrate(&pool).await.unwrap();
        let applied = applied(&pool).await;
        assert!(applied.len() >= RELEASED.len());
        for (row, released) in applied.iter().zip(RELEASED) {
            assert_eq!((row.0, row.1.as_str(), row.2.as_str()), released);
        }
    }

    #[tokio::test]
    async fn a_database_from_a_released_version_opens_and_keeps_its_rows() {
        let pool = released_database().await;
        sqlx::raw_sql(
            "INSERT INTO video_info (video_id, title, url, host) VALUES ('v1', '日本語', 'https://x/v1', 'x');
             INSERT INTO downloads (download_id, download_status, video_id, format_id) VALUES ('d1', 'paused', 'v1', '18');
             INSERT INTO settings (key, value) VALUES ('theme', '{\"value\":\"dark\"}');",
        )
        .execute(&pool)
        .await
        .unwrap();

        migrate(&pool).await.unwrap();

        let row: (String, String) = sqlx::query_as(
            "SELECT d.download_status, v.title FROM downloads d JOIN video_info v USING (video_id)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(row, ("paused".into(), "日本語".into()));
        let theme: String = sqlx::query_scalar("SELECT value FROM settings WHERE key = 'theme'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(theme, r#"{"value":"dark"}"#);
    }

    #[tokio::test]
    async fn migrating_twice_changes_nothing() {
        let pool = memory().await;
        migrate(&pool).await.unwrap();
        let before = applied(&pool).await;
        migrate(&pool).await.unwrap();
        assert_eq!(applied(&pool).await, before);
    }

    #[tokio::test]
    async fn a_changed_migration_is_refused() {
        let pool = released_database().await;
        sqlx::query("UPDATE _sqlx_migrations SET checksum = x'00' WHERE version = 1").execute(&pool).await.unwrap();
        assert!(migrate(&pool).await.is_err());
    }
}

//! Every setting of the app, with its default.

pub use crate::downloader::settings::{CustomCommand, DownloadSettings};
use crate::sidecar::is_flatpak;
use crate::stored::{Store, Table};
use crate::tools::ytdlp::Platform;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Dark,
    Light,
    #[default]
    System,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorScheme {
    #[default]
    Default,
    Blue,
    Green,
    Orange,
    Red,
    Rose,
    Violet,
    Yellow,
}

/// Field names are the keys in the database.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The ones that affect yt-dlp.
    #[serde(flatten)]
    pub downloads: DownloadSettings,
    pub ytdlp_update_channel: String,
    pub ytdlp_auto_update: bool,
    pub theme: Theme,
    pub color_scheme: ColorScheme,
    /// Empty for the default folder.
    pub download_dir: String,
    pub enable_notifications: bool,
    pub update_notification: bool,
    pub download_completion_notification: bool,
    pub quit_on_close: bool,
    /// Whether the app stays when the system starts it. Flatpak never starts it.
    pub autostart: bool,
    pub websocket_port: u16,
    /// `best`, or the largest size of the video in previews, such as `1080`.
    pub preview_format: String,
    /// Whether starting a download leads to the queue.
    pub open_queue_on_start: bool,
    /// One choice for both, see `sponsored.rs` and `activity.rs`.
    pub telemetry_and_sponsored_content: bool,
}

/// On Linux an update asks for the password, except under Flatpak, which has a copy of its own.
fn updates_ytdlp_by_default(platform: Platform, flatpak: bool) -> bool {
    platform != Platform::Linux || flatpak
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            downloads: DownloadSettings::default(),
            ytdlp_update_channel: "nightly".into(),
            ytdlp_auto_update: updates_ytdlp_by_default(Platform::current(), is_flatpak()),
            theme: Theme::default(),
            color_scheme: ColorScheme::default(),
            download_dir: String::new(),
            enable_notifications: false,
            update_notification: true,
            download_completion_notification: false,
            quit_on_close: false,
            autostart: !is_flatpak(),
            websocket_port: 53511,
            preview_format: "best".into(),
            open_queue_on_start: true,
            telemetry_and_sponsored_content: true,
        }
    }
}

impl Settings {
    /// The largest short side of the videos in previews.
    pub fn preview_max_side(&self) -> Option<f64> {
        self.preview_format.parse::<u32>().ok().map(f64::from)
    }
}

pub fn store(pool: SqlitePool) -> Store<Settings> {
    Store::new(pool, Table::Settings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::downloader::repo::testing::memory_pool;
    use crate::downloader::repo::Repo;
    use crate::stored::from_stored;
    use serde_json::{json, to_value};

    /// Every key and default of the Tauri app. Changing one changes the app for existing users, whose
    /// database only holds what they changed.
    #[test]
    fn the_defaults_are_those_of_earlier_versions() {
        let mut expected: serde_json::Value = serde_json::from_str(r#"{
            "ytdlp_update_channel": "nightly", "theme": "system",
            "color_scheme": "default", "download_dir": "", "prefer_video_over_playlist": true,
            "strict_downloadablity_check": false, "max_parallel_downloads": 2, "max_retries": 5,
            "use_proxy": false, "proxy_url": "", "use_rate_limit": false, "rate_limit": 1048576.0,
            "video_format": "auto", "audio_format": "auto", "always_reencode_video": false,
            "embed_video_metadata": false, "embed_audio_metadata": false, "embed_video_thumbnail": false,
            "embed_audio_thumbnail": false, "use_cookies": false, "import_cookies_from": "browser",
            "cookies_browser": "firefox", "cookies_file": "", "use_sponsorblock": false,
            "sponsorblock_mode": "remove", "sponsorblock_remove": "default", "sponsorblock_mark": "default",
            "sponsorblock_remove_categories": [], "sponsorblock_mark_categories": [], "use_aria2": false,
            "use_force_internet_protocol": false, "force_internet_protocol": "ipv4",
            "use_custom_commands": false, "custom_commands": [],
            "filename_template": "%(title|Untitled)s_%(resolution|unknown)s", "debug_mode": false,
            "log_verbose": true, "log_progress": false, "enable_notifications": false,
            "update_notification": true, "download_completion_notification": false, "use_delay": true,
            "use_search_delay": false, "delay_mode": "auto", "min_sleep_interval": 10.0,
            "max_sleep_interval": 20.0, "request_sleep_interval": 1.0, "delay_playlist_only": true,
            "use_potoken": false, "disable_innertube": false, "pot_server_port": 4416,
            "windows_filenames": true, "restrict_filenames": true, "unique_filenames": true,
            "quit_on_close": false, "websocket_port": 53511
        }"#).unwrap();
        expected["ytdlp_auto_update"] = updates_ytdlp_by_default(Platform::current(), is_flatpak()).into();
        // Newer than the Tauri app.
        expected["preview_format"] = "best".into();
        expected["open_queue_on_start"] = true.into();
        expected["telemetry_and_sponsored_content"] = true.into();
        expected["autostart"] = (!is_flatpak()).into();
        assert_eq!(to_value(Settings::default()).unwrap(), expected);
    }

    #[test]
    fn ytdlp_is_only_updated_by_itself_where_that_needs_no_password() {
        assert!(updates_ytdlp_by_default(Platform::Windows, false));
        assert!(updates_ytdlp_by_default(Platform::MacOs, false));
        assert!(updates_ytdlp_by_default(Platform::Linux, true));
        assert!(!updates_ytdlp_by_default(Platform::Linux, false));
    }

    #[test]
    fn the_preview_format_is_the_largest_size() {
        let max = |format: &str| {
            let stored = json!({"preview_format": format});
            from_stored::<Settings>(stored.as_object().unwrap()).preview_max_side()
        };
        assert_eq!(Settings::default().preview_max_side(), None);
        assert_eq!((max("best"), max("1080"), max("nonsense")), (None, Some(1080.), None));
    }

    #[test]
    fn stored_values_reach_both_kinds_of_settings() {
        let stored = json!({"theme": "dark", "color_scheme": "rose", "max_retries": 9, "quit_on_close": true});
        let s: Settings = from_stored(stored.as_object().unwrap());
        assert_eq!((s.theme, s.color_scheme, s.quit_on_close), (Theme::Dark, ColorScheme::Rose, true));
        assert_eq!((s.downloads.max_retries, s.downloads.max_parallel_downloads), (9, 2));
    }

    #[test]
    fn an_unknown_theme_only_loses_the_theme() {
        let stored = json!({"theme": "sepia", "websocket_port": 99999, "use_aria2": true});
        let s: Settings = from_stored(stored.as_object().unwrap());
        assert_eq!((s.theme, s.websocket_port, s.downloads.use_aria2), (Theme::System, 53511, true));
    }

    #[tokio::test]
    async fn the_downloader_sees_saved_settings() {
        let pool = memory_pool().await;
        store(pool.clone())
            .update(|s| {
                s.theme = Theme::Light;
                s.downloads.max_parallel_downloads = 4;
                s.downloads.rate_limit = 2048.0;
                s.downloads.custom_commands.push(CustomCommand::new("Label", "--args"));
            })
            .await
            .unwrap();
        let seen = Repo::new(pool.clone()).load_settings().await.unwrap();
        assert_eq!((seen.max_parallel_downloads, seen.rate_limit), (4, 2048.0));
        assert_eq!(seen.custom_commands[0].args, "--args");
        assert_eq!(store(pool).load().await.unwrap().theme, Theme::Light);
    }

    #[test]
    fn custom_commands_get_their_own_id() {
        let (a, b) = (CustomCommand::new("L", "A"), CustomCommand::new("L", "A"));
        assert!(!a.id.is_empty() && a.id != b.id);
        assert_eq!((a.label.as_str(), a.args.as_str()), ("L", "A"));
    }
}

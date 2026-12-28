//! The Tauri-facing surface of the downloader: managed state, UI events and `#[tauri::command]`s.
//!
//! Events (all payloads are JSON):
//! * `download://state`    – a full `DownloadState` row, whenever a download changes status
//! * `download://progress` – `{download_id, status, item, progress, speed, downloaded, total, eta}`
//! * `download://removed`  – `{download_id}`
//! * `app://log`           – `{level, source, message}` with level `info|warning|error|progress`;
//!   shared by the downloader and the helper tools

use neodlp_core::app::Core;
use neodlp_core::downloader::files::move_partial;
use neodlp_core::downloader::manager::{LogLevel, MetadataParams, Paths, StartParams};
use neodlp_core::downloader::repo::DownloadState;
use neodlp_core::logic::startup::partial_dir;
use serde::Serialize;
use serde_json::Value;
use std::path::PathBuf;
use tauri::State;

pub const STATE_EVENT: &str = "download://state";
pub const PROGRESS_EVENT: &str = "download://progress";
pub const REMOVED_EVENT: &str = "download://removed";
pub const LOG_EVENT: &str = "app://log";

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct RemovedEvent<'a> {
    pub download_id: &'a str,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct LogEvent<'a> {
    pub level: LogLevel,
    pub source: &'a str,
    pub message: &'a str,
}

#[tauri::command]
pub async fn fetch_video_metadata(
    core: State<'_, Core>,
    params: MetadataParams,
) -> Result<Value, String> {
    core.downloads.fetch_video_metadata(params).await
}

#[tauri::command]
pub fn cancel_metadata_fetch(core: State<'_, Core>) {
    core.downloads.cancel_metadata_fetch();
}

#[tauri::command]
pub async fn start_download(
    core: State<'_, Core>,
    params: StartParams,
) -> Result<String, String> {
    core.downloads.start_download(params).await
}

#[tauri::command]
pub async fn pause_download(core: State<'_, Core>, download_id: String) -> Result<(), String> {
    core.downloads.pause_download(&download_id).await
}

#[tauri::command]
pub async fn resume_download(core: State<'_, Core>, download_id: String) -> Result<(), String> {
    core.downloads.resume_download(&download_id).await
}

/// Cancels a running download, or deletes a stored one (queued, paused, errored, completed).
#[tauri::command]
pub async fn cancel_download(core: State<'_, Core>, download_id: String) -> Result<(), String> {
    core.downloads.cancel_download(&download_id).await
}

#[tauri::command]
pub async fn list_download_states(core: State<'_, Core>) -> Result<Vec<DownloadState>, String> {
    core.downloads.list_states().await
}

/// Where yt-dlp keeps partial files and puts finished ones.
// Async on purpose: it starts background work, which needs the async runtime.
#[tauri::command]
pub async fn set_download_paths(core: State<'_, Core>, temp_dir: String, download_dir: String) -> Result<(), String> {
    // The UI may call this twice in a row at startup. Files must not be moved by both, and nothing may
    // start before they are where yt-dlp looks for them.
    static ORDER: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _turn = ORDER.lock().await;
    if cfg!(target_os = "linux") {
        let new = PathBuf::from(&temp_dir);
        let moving = move || move_partial(&partial_dir(&std::env::temp_dir()), &new);
        match tauri::async_runtime::spawn_blocking(moving).await {
            Ok(Ok(0)) => {}
            Ok(Ok(count)) => log::info!("Moved {count} unfinished file(s) out of the temporary folder"),
            Ok(Err(e)) => log::warn!("Could not move all unfinished downloads: {e}"),
            Err(e) => log::warn!("Could not move unfinished downloads: {e}"),
        }
    }
    core.downloads.set_paths(Paths { temp_dir, download_dir });
    Ok(())
}

/// Pauses every download; called before the app quits.
#[tauri::command]
pub async fn shutdown_downloads(core: State<'_, Core>) -> Result<(), String> {
    core.downloads.shutdown().await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use neodlp_core::downloader::manager::ProgressEvent;
    use serde_json::json;

    #[test]
    fn event_names_are_valid_tauri_event_names() {
        for name in [STATE_EVENT, PROGRESS_EVENT, REMOVED_EVENT, LOG_EVENT] {
            assert!(
                name.chars().all(|c| c.is_ascii_alphanumeric() || "-/:_".contains(c)),
                "{name}"
            );
        }
    }

    #[test]
    fn log_events_use_lowercase_levels() {
        for (level, expected) in [
            (LogLevel::Info, "info"),
            (LogLevel::Warning, "warning"),
            (LogLevel::Error, "error"),
            (LogLevel::Progress, "progress"),
        ] {
            let value = serde_json::to_value(LogEvent { level, source: "NEODLP", message: "m" }).unwrap();
            assert_eq!(value, json!({"level": expected, "source": "NEODLP", "message": "m"}));
        }
    }

    #[test]
    fn removed_and_progress_payload_shapes() {
        assert_eq!(
            serde_json::to_value(RemovedEvent { download_id: "d1" }).unwrap(),
            json!({"download_id": "d1"})
        );
        let progress = ProgressEvent {
            download_id: "d1".into(),
            status: Some("downloading".into()),
            item: Some("1/2".into()),
            progress: Some(50.5),
            speed: None,
            downloaded: Some(10),
            total: Some(20),
            eta: Some(3),
            frame: Some(120),
            fps: Some(30.5),
        };
        assert_eq!(
            serde_json::to_value(progress).unwrap(),
            json!({
                "download_id": "d1", "status": "downloading", "item": "1/2", "progress": 50.5,
                "speed": null, "downloaded": 10, "total": 20, "eta": 3, "frame": 120, "fps": 30.5
            })
        );
    }

    #[test]
    fn a_download_state_serializes_flat_like_the_old_ts_type() {
        let mut state = DownloadState::default();
        state.record.download_id = "d1".into();
        state.record.download_status = "queued".into();
        state.title = "日本語".into();
        let value = serde_json::to_value(&state).unwrap();
        assert_eq!(value["download_id"], "d1");
        assert_eq!(value["download_status"], "queued");
        assert_eq!(value["title"], "日本語");
        assert!(value.get("record").is_none(), "the record must be flattened");
        assert!(value.get("playlist_title").is_some());
    }

    #[test]
    fn start_params_accept_the_frontend_shape() {
        let params: StartParams = serde_json::from_value(json!({
            "url": "https://x/v",
            "selectedFormat": "137+140",
            "downloadConfig": {
                "output_format": "mkv", "embed_metadata": true, "embed_thumbnail": null,
                "square_crop_thumbnail": null, "sponsorblock": null, "custom_command": null,
                "trim_stamps": [1.5, 20]
            },
            "selectedSubtitles": "en",
            "playlistItems": "1,2",
            "overrideTbr": 256.0,
            "overrideFilesize": 1000
        }))
        .unwrap();
        assert_eq!(params.selected_format, "137+140");
        assert_eq!(params.download_config.output_format.as_deref(), Some("mkv"));
        assert_eq!(params.download_config.trim_stamps, Some(vec![1.5, 20.0]));
        assert_eq!(params.playlist_items.as_deref(), Some("1,2"));
        assert_eq!(params.override_filesize, Some(1000));
    }
}

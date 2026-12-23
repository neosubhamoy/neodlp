//! The Tauri-facing surface of the helper tools.
//!
//! Events:
//! * `pot://state` – `{running, starting, pid}` whenever the PO-token server changes state
//! * `app://log`   – shared log channel (see `downloader::commands`)

use neodlp_core::app::Core;
use neodlp_core::tools::pot::PotStatus;
use neodlp_core::tools::ytdlp::UpdateOutcome;
use tauri::State;

pub const POT_STATE_EVENT: &str = "pot://state";

// Stopping is idempotent: nothing running is not an error, so callers needn't check the status first.
#[tauri::command]
pub async fn stop_pot_server(core: State<'_, Core>) -> Result<(), String> {
    core.pot.shutdown();
    Ok(())
}

/// The frontend only says "settings changed" (after saving them); the backend decides. Async on
/// purpose: starting the server spawns background tasks, which needs the async runtime.
#[tauri::command]
pub async fn sync_pot_server(core: State<'_, Core>) -> Result<(), String> {
    core.sync_pot().await
}

#[tauri::command]
pub fn get_pot_status(core: State<'_, Core>) -> PotStatus {
    core.pot.status()
}

#[tauri::command]
pub async fn get_ytdlp_version(core: State<'_, Core>) -> Result<String, String> {
    core.ytdlp.version().await
}

#[tauri::command]
pub async fn update_ytdlp(core: State<'_, Core>, channel: String) -> Result<UpdateOutcome, String> {
    core.ytdlp.update(&channel).await
}

#[tauri::command]
pub async fn register_macos(core: State<'_, Core>) -> Result<(), String> {
    core.register_macos().await
}

#[tauri::command]
pub async fn register_linux(core: State<'_, Core>) -> Result<(), String> {
    core.register_linux().await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_pot_state_event_has_the_shape_the_frontend_reads() {
        let status = PotStatus { running: true, starting: false, pid: Some(4242) };
        assert_eq!(
            serde_json::to_value(status).unwrap(),
            json!({"running": true, "starting": false, "pid": 4242})
        );
        assert_eq!(
            serde_json::to_value(PotStatus::default()).unwrap(),
            json!({"running": false, "starting": false, "pid": null})
        );
    }

    #[test]
    fn update_outcomes_are_tagged_by_status() {
        assert_eq!(
            serde_json::to_value(UpdateOutcome::Updated { elevated: true }).unwrap(),
            json!({"status": "updated", "elevated": true})
        );
        assert_eq!(
            serde_json::to_value(UpdateOutcome::Failed { message: "denied".into() }).unwrap(),
            json!({"status": "failed", "message": "denied"})
        );
        assert_eq!(
            serde_json::to_value(UpdateOutcome::Error { message: "gone".into() }).unwrap(),
            json!({"status": "error", "message": "gone"})
        );
    }

    #[test]
    fn the_event_name_is_a_valid_tauri_event_name() {
        assert!(POT_STATE_EVENT.chars().all(|c| c.is_ascii_alphanumeric() || "-/:_".contains(c)));
    }
}

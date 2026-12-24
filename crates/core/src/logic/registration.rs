//! What follows after the integration files are copied into place (see `tools/register.rs`).

use std::future::Future;

/// Registers this app version. `update_ytdlp` is for Flatpak, where registering installs a copy of
/// yt-dlp that should be brought up to date.
pub async fn register(
    copy_files: impl Future<Output = Result<(), String>>,
    save_version: impl Future<Output = Result<(), String>>,
    update_ytdlp: Option<impl Future<Output = ()>>,
) -> Result<(), String> {
    copy_files.await?;
    if let Err(e) = save_version.await {
        log::warn!("Could not remember the registered version: {e}");
    }
    if let Some(update) = update_ytdlp {
        update.await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    async fn step(log: &Mutex<Vec<&'static str>>, name: &'static str, result: Result<(), String>) -> Result<(), String> {
        log.lock().unwrap().push(name);
        result
    }

    #[tokio::test]
    async fn the_version_is_recorded_after_registering() {
        let log = Mutex::default();
        let update = None::<std::future::Ready<()>>;
        register(step(&log, "register", Ok(())), step(&log, "save", Ok(())), update).await.unwrap();
        assert_eq!(*log.lock().unwrap(), ["register", "save"]);
    }

    #[tokio::test]
    async fn flatpak_updates_its_fresh_ytdlp_copy_last() {
        let log = Mutex::default();
        let update = async { drop(step(&log, "update", Ok(())).await) };
        register(step(&log, "register", Ok(())), step(&log, "save", Ok(())), Some(update)).await.unwrap();
        assert_eq!(*log.lock().unwrap(), ["register", "save", "update"]);
    }

    #[tokio::test]
    async fn nothing_follows_a_failed_registration() {
        let log = Mutex::default();
        let update = async { drop(step(&log, "update", Ok(())).await) };
        let failed = step(&log, "register", Err("Failed to copy yt-dlp".into()));
        let result = register(failed, step(&log, "save", Ok(())), Some(update)).await;
        assert_eq!(result, Err("Failed to copy yt-dlp".into()));
        assert_eq!(*log.lock().unwrap(), ["register"]);
    }

    /// It only means registering again at the next launch.
    #[tokio::test]
    async fn failing_to_record_the_version_is_not_a_failure() {
        let log = Mutex::default();
        let update = async { drop(step(&log, "update", Ok(())).await) };
        let save = step(&log, "save", Err("disk full".into()));
        register(step(&log, "register", Ok(())), save, Some(update)).await.unwrap();
        assert_eq!(*log.lock().unwrap(), ["register", "save", "update"]);
    }
}

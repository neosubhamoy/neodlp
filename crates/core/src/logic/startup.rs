//! What to do once per launch, decided after the settings and stored values are loaded.

use crate::downloader::manager::Paths;
use crate::tools::ytdlp::Platform;
use std::path::{Path, PathBuf};

const YTDLP_UPDATE_INTERVAL_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone)]
pub struct Facts<'a> {
    pub platform: Platform,
    pub flatpak: bool,
    pub app_version: &'a str,
    /// The app version that last registered on this platform.
    pub registered_version: Option<&'a str>,
    pub ytdlp_auto_update: bool,
    /// Times are in milliseconds since 1970.
    pub ytdlp_last_check: Option<i64>,
    pub now: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupPlan {
    /// Copy the integration files into place. On Windows the installer does this.
    pub register: bool,
    pub check_app_update: bool,
    pub update_ytdlp: bool,
}

impl StartupPlan {
    pub fn new(facts: &Facts) -> Self {
        let outdated = facts.registered_version != Some(facts.app_version);
        let register = outdated && facts.platform != Platform::Windows;
        let update_due = facts
            .ytdlp_last_check
            .is_none_or(|last_check| facts.now - last_check > YTDLP_UPDATE_INTERVAL_MS);
        Self {
            register,
            // Flatpak updates its apps itself.
            check_app_update: !facts.flatpak,
            // Under Flatpak, registering installs yt-dlp and then updates it.
            update_ytdlp: facts.ytdlp_auto_update && update_due && !(facts.flatpak && register),
        }
    }
}

/// For unfinished downloads, below the system's folder for temporary files.
pub fn partial_dir(temp: &Path) -> PathBuf {
    temp.join("com.neosubhamoy.neodlp").join("downloads")
}

/// Where downloads go. `chosen` is the `download_dir` setting, empty for the default.
/// These locations can't change: paused downloads resume from their partial files.
/// `temp` is the system's folder for temporary files, or nothing if it is of no use: on Linux it is
/// often in memory and too small for a video, and Flatpak's doesn't last.
pub fn download_paths(chosen: &str, downloads: &Path, temp: Option<&Path>) -> Paths {
    let app_dir = downloads.join("NeoDLP");
    let temp_dir = temp.map_or_else(|| app_dir.join(".tempdownloads"), partial_dir);
    let text = |path: &Path| path.to_string_lossy().into_owned();
    Paths {
        temp_dir: text(&temp_dir),
        download_dir: if chosen.is_empty() { text(&app_dir) } else { chosen.into() },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    const NOW: i64 = 1_800_000_000_000;
    const DAY: i64 = 86_400_000;

    /// A registered, up-to-date installation.
    fn facts() -> Facts<'static> {
        Facts {
            platform: Platform::Linux,
            flatpak: false,
            app_version: "1.0.0",
            registered_version: Some("1.0.0"),
            ytdlp_auto_update: true,
            ytdlp_last_check: Some(NOW - 1000),
            now: NOW,
        }
    }

    fn plan(change: impl FnOnce(&mut Facts<'static>)) -> StartupPlan {
        let mut facts = facts();
        change(&mut facts);
        StartupPlan::new(&facts)
    }

    #[test]
    fn a_settled_installation_only_checks_for_an_app_update() {
        assert_eq!(plan(|_| ()), StartupPlan { register: false, check_app_update: true, update_ytdlp: false });
    }

    #[test]
    fn a_new_version_registers_again() {
        assert!(plan(|f| f.registered_version = None).register);
        assert!(plan(|f| f.registered_version = Some("0.4.5")).register);
        assert!(plan(|f| { f.registered_version = None; f.platform = Platform::MacOs }).register);
        assert!(!plan(|f| { f.registered_version = None; f.platform = Platform::Windows }).register);
    }

    #[test]
    fn ytdlp_updates_at_most_once_a_day() {
        assert!(plan(|f| f.ytdlp_last_check = None).update_ytdlp);
        assert!(plan(|f| f.ytdlp_last_check = Some(NOW - DAY - 1)).update_ytdlp);
        assert!(!plan(|f| f.ytdlp_last_check = Some(NOW - DAY)).update_ytdlp);
        assert!(!plan(|f| { f.ytdlp_last_check = None; f.ytdlp_auto_update = false }).update_ytdlp);
    }

    #[test]
    fn flatpak_updates_the_app_itself() {
        assert!(!plan(|f| f.flatpak = true).check_app_update);
        assert!(plan(|f| { f.flatpak = true; f.ytdlp_last_check = None }).update_ytdlp);
    }

    /// Registering installs Flatpak's own copy of yt-dlp and updates it, so there is nothing to
    /// update before, nor right after.
    #[test]
    fn flatpak_leaves_updating_ytdlp_to_the_registration() {
        let p = plan(|f| { f.flatpak = true; f.registered_version = None; f.ytdlp_last_check = None });
        assert!(p.register && !p.update_ytdlp);
        let p = plan(|f| { f.registered_version = None; f.ytdlp_last_check = None });
        assert!(p.register && p.update_ytdlp, "elsewhere the two are unrelated");
    }

    #[test]
    fn downloads_go_to_an_app_folder_unless_another_was_chosen() {
        let paths = |chosen, temp| download_paths(chosen, Path::new("/dl"), temp);
        let join = |parts: &[&str]| parts.iter().collect::<std::path::PathBuf>().to_string_lossy().into_owned();
        let p = paths("", Some(Path::new("/tmp")));
        assert_eq!(p.download_dir, join(&["/dl", "NeoDLP"]));
        assert_eq!(p.temp_dir, join(&["/tmp", "com.neosubhamoy.neodlp", "downloads"]));
        let p = paths("/videos", None);
        assert_eq!(p.download_dir, "/videos");
        assert_eq!(p.temp_dir, join(&["/dl", "NeoDLP", ".tempdownloads"]));
    }
}

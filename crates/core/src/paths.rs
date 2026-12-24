//! Where the app keeps its files. These are the folders every earlier version used, so they can't
//! change without losing the user's downloads and settings.

use crate::config::get_config_path;
use crate::tools::ytdlp::Platform;
use directories::{BaseDirs, UserDirs};
use std::path::{Path, PathBuf};

pub const APP_ID: &str = "com.neosubhamoy.neodlp";
pub const APP_NAME: &str = "NeoDLP";

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub log_dir: PathBuf,
    /// The user's data folder, shared by all apps.
    pub data_dir: PathBuf,
    pub home_dir: PathBuf,
    pub downloads_dir: PathBuf,
    /// What the installer put in place, such as the yt-dlp plugins.
    pub resource_dir: PathBuf,
    /// `msghost-config.json`, shared with the native-messaging host.
    pub extension_config: PathBuf,
}

/// The user's folders, as the system names them.
#[derive(Debug, Clone)]
struct Base {
    home: PathBuf,
    config: PathBuf,
    cache: PathBuf,
    data: PathBuf,
    local_data: PathBuf,
    downloads: Option<PathBuf>,
}

impl AppPaths {
    pub fn current() -> Result<Self, String> {
        let dirs = BaseDirs::new().ok_or("Could not find the user's home folder")?;
        let exe = std::env::current_exe().map_err(|e| format!("Could not locate the app: {e}"))?;
        let exe_dir = exe.parent().ok_or("The executable has no parent folder")?;
        let app_dir = std::env::var_os("APPDIR").map(PathBuf::from);
        let base = Base {
            home: dirs.home_dir().into(),
            config: dirs.config_dir().into(),
            cache: dirs.cache_dir().into(),
            data: dirs.data_dir().into(),
            local_data: dirs.data_local_dir().into(),
            downloads: UserDirs::new().and_then(|dirs| dirs.download_dir().map(Into::into)),
        };
        let platform = Platform::current();
        Ok(Self {
            resource_dir: resource_dir(exe_dir, platform, app_dir.as_deref()),
            extension_config: get_config_path().ok_or("Could not determine config path")?,
            ..Self::from_base(base, platform)
        })
    }

    /// Everything but the two paths that don't depend on the user's folders.
    fn from_base(base: Base, platform: Platform) -> Self {
        let log_dir = match platform {
            Platform::MacOs => base.home.join("Library/Logs").join(APP_ID),
            _ => base.local_data.join(APP_ID).join("logs"),
        };
        Self {
            config_dir: base.config.join(APP_ID),
            cache_dir: base.cache.join(APP_ID),
            log_dir,
            data_dir: base.data,
            downloads_dir: base.downloads.unwrap_or_else(|| base.home.join("Downloads")),
            home_dir: base.home,
            resource_dir: PathBuf::new(),
            extension_config: PathBuf::new(),
        }
    }
}

/// `app_dir` is where an AppImage is mounted.
fn resource_dir(exe_dir: &Path, platform: Platform, app_dir: Option<&Path>) -> PathBuf {
    // Cargo leaves this file in its output folder.
    if exe_dir.join(".cargo-lock").exists() {
        return exe_dir.into();
    }
    match platform {
        Platform::Windows => exe_dir.into(),
        Platform::MacOs => exe_dir.join("../Resources"),
        Platform::Linux => {
            let installed = Path::new("usr/lib").join(APP_NAME);
            match exe_dir.join("../lib").join(APP_NAME).canonicalize() {
                Ok(dir) => dir,
                Err(_) => app_dir.unwrap_or(Path::new("/")).join(installed),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Base {
        Base {
            home: "/h".into(),
            config: "/h/.config".into(),
            cache: "/h/.cache".into(),
            data: "/h/.local/share".into(),
            local_data: "/h/local".into(),
            downloads: None,
        }
    }

    /// These are where 0.4.5 keeps everything; moving them would lose the user's downloads.
    #[test]
    fn folders_are_the_ones_earlier_versions_used() {
        let paths = AppPaths::from_base(base(), Platform::Linux);
        assert_eq!(paths.config_dir, Path::new("/h/.config/com.neosubhamoy.neodlp"));
        assert_eq!(paths.cache_dir, Path::new("/h/.cache/com.neosubhamoy.neodlp"));
        assert_eq!(paths.log_dir, Path::new("/h/local/com.neosubhamoy.neodlp/logs"));
        assert_eq!(paths.data_dir, Path::new("/h/.local/share"));
        assert_eq!(paths.home_dir, Path::new("/h"));
        let mac = AppPaths::from_base(base(), Platform::MacOs);
        assert_eq!(mac.log_dir, Path::new("/h/Library/Logs/com.neosubhamoy.neodlp"));
        let windows = AppPaths::from_base(base(), Platform::Windows);
        assert_eq!(windows.log_dir, Path::new("/h/local/com.neosubhamoy.neodlp/logs"));
    }

    #[test]
    fn downloads_go_to_the_home_folder_when_the_system_names_no_place() {
        assert_eq!(AppPaths::from_base(base(), Platform::Linux).downloads_dir, Path::new("/h/Downloads"));
        let known = Base { downloads: Some("/h/Téléchargements".into()), ..base() };
        assert_eq!(AppPaths::from_base(known, Platform::Linux).downloads_dir, Path::new("/h/Téléchargements"));
    }

    #[test]
    fn installed_resources_are_found_per_platform() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("usr/bin");
        std::fs::create_dir_all(&bin).unwrap();
        assert_eq!(resource_dir(&bin, Platform::Windows, None), bin);
        assert_eq!(resource_dir(&bin, Platform::Linux, None), Path::new("/usr/lib/NeoDLP"));
        assert_eq!(
            resource_dir(&bin, Platform::Linux, Some(Path::new("/tmp/app"))),
            Path::new("/tmp/app/usr/lib/NeoDLP")
        );
        let lib = dir.path().join("usr/lib/NeoDLP");
        std::fs::create_dir_all(&lib).unwrap();
        assert_eq!(resource_dir(&bin, Platform::Linux, None), lib.canonicalize().unwrap());
        assert_eq!(resource_dir(&bin, Platform::MacOs, None), bin.join("../Resources"));
    }

    #[test]
    fn a_development_build_keeps_its_resources_next_to_the_executable() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(".cargo-lock"), "").unwrap();
        for platform in [Platform::Linux, Platform::MacOs, Platform::Windows] {
            assert_eq!(resource_dir(dir.path(), platform, None), dir.path());
        }
    }

    #[test]
    fn this_machine_has_every_folder() {
        let paths = AppPaths::current().unwrap();
        assert!(paths.config_dir.ends_with("com.neosubhamoy.neodlp"));
        assert!(paths.home_dir.is_absolute());
    }
}

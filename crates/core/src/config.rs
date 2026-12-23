use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// `msghost-config.json`. The native-messaging host reads only `port` from the same file.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Config {
    pub port: u16,
    /// Whether the extension WebSocket server should run (it starts at launch when set). Files
    /// written before this existed lack it and mean "run".
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
}

fn enabled_by_default() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Self { port: 53511, enabled: enabled_by_default() }
    }
}

pub fn get_config_dir() -> Option<PathBuf> {
    ProjectDirs::from("com", "neosubhamoy", "neodlp")
        .map(|proj_dirs| proj_dirs.config_dir().to_path_buf())
}

pub fn get_config_path() -> Option<PathBuf> {
    get_config_dir().map(|dir| dir.join("msghost-config.json"))
}

/// The saved config, or the defaults if there is none or it can't be read.
pub fn load_from(path: &Path) -> Config {
    fs::read_to_string(path)
        .ok()
        .and_then(|content| serde_json::from_str(&content).ok())
        .unwrap_or_default()
}

pub fn save_to(path: &Path, config: &Config) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("Failed to create config directory: {e}"))?;
    }
    let content = serde_json::to_string_pretty(config)
        .map_err(|e| format!("Failed to serialize config: {e}"))?;
    fs::write(path, content).map_err(|e| format!("Failed to write config file: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_config_from_before_the_enabled_flag_keeps_its_port_and_runs() {
        let config: Config = serde_json::from_str(r#"{"port": 55555}"#).unwrap();
        assert_eq!(config.port, 55555);
        assert!(config.enabled);
    }

    #[test]
    fn the_enabled_flag_round_trips() {
        let config = Config { port: 54000, enabled: false };
        let back: Config = serde_json::from_str(&serde_json::to_string(&config).unwrap()).unwrap();
        assert_eq!((back.port, back.enabled), (54000, false));
    }

    #[test]
    fn the_server_runs_by_default() {
        assert!(Config::default().enabled);
    }

    #[test]
    fn a_missing_or_broken_file_means_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.json");
        assert_eq!(load_from(&path).port, 53511);
        fs::write(&path, "{broken").unwrap();
        assert_eq!(load_from(&path).port, 53511);
    }
}

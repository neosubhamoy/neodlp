//! `integrations.json`: which servers for other programs run, where, and who may use them.

use super::Integration;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

/// Programs that look for leaked secrets recognize them by their start.
const TOKEN_START: &str = "neodlp_";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerConfig {
    pub port: u16,
    /// Off until the user turns it on.
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub token: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub api: ServerConfig,
    pub mcp: ServerConfig,
}

impl Default for Config {
    fn default() -> Self {
        let server = |of: Integration| ServerConfig {
            port: of.default_port(),
            enabled: false,
            token: String::new(),
        };
        Self {
            api: server(Integration::Api),
            mcp: server(Integration::Mcp),
        }
    }
}

impl Config {
    pub fn of(&self, integration: Integration) -> &ServerConfig {
        match integration {
            Integration::Api => &self.api,
            Integration::Mcp => &self.mcp,
        }
    }

    pub fn of_mut(&mut self, integration: Integration) -> &mut ServerConfig {
        match integration {
            Integration::Api => &mut self.api,
            Integration::Mcp => &mut self.mcp,
        }
    }

    /// The defaults if there is none or it can't be read. Every server has a token afterwards.
    pub fn load(path: &Path) -> Self {
        let saved = fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok());
        let mut config: Self = saved.unwrap_or_default();
        for integration in Integration::ALL {
            let server = config.of_mut(integration);
            // Without one, everybody would be let in.
            if server.token.len() < TOKEN_START.len() + 32 {
                server.token = new_token();
            }
        }
        config
    }

    /// Only the user may read it.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let failed = |e: std::io::Error| format!("Could not write {}: {e}", path.display());
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(failed)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        // Renamed at the end, so that a crash can't leave half of it.
        let new = path.with_extension("json.new");
        let _ = fs::remove_file(&new);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options
            .open(&new)
            .and_then(|mut file| file.write_all(text.as_bytes()))
            .map_err(failed)?;
        fs::rename(&new, path).map_err(failed)
    }
}

pub fn new_token() -> String {
    let mut bytes = [0; 32];
    // The system's generator only fails where nothing else would work either.
    getrandom::fill(&mut bytes).expect("the system has no random numbers");
    format!("{TOKEN_START}{}", URL_SAFE_NO_PAD.encode(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_runs_until_it_is_turned_on() {
        let dir = tempfile::tempdir().unwrap();
        let config = Config::load(&dir.path().join("none.json"));
        assert!(!config.api.enabled && !config.mcp.enabled);
        assert_eq!((config.api.port, config.mcp.port), (53512, 53513));
        assert_ne!(config.api.token, config.mcp.token);
        assert_eq!(config.api.token.len(), "neodlp_".len() + 43);
    }

    #[test]
    fn it_is_kept_and_private() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("new/integrations.json");
        let mut config = Config::load(&path);
        config.mcp.enabled = true;
        config.save(&path).unwrap();
        config.mcp.port = 50001;
        config.save(&path).unwrap();
        assert_eq!(Config::load(&path), config);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }

    #[test]
    fn a_broken_file_or_an_empty_token_lets_nobody_in() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.json");
        for text in [
            "{broken",
            r#"{"api": {"port": 50000, "enabled": true, "token": ""}}"#,
        ] {
            fs::write(&path, text).unwrap();
            assert!(Config::load(&path).api.token.len() > 40, "{text}");
        }
    }
}

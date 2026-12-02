use serde::Deserialize;
use std::path::Path;

use crate::support::error::{AppError, AppResult};

#[derive(Debug, Clone, Deserialize)]
pub struct Settings {
    #[serde(default = "default_sleep")]
    pub sleep_seconds: u64,
}

fn default_sleep() -> u64 {
    3600
}

#[derive(Debug, Clone, Deserialize)]
pub struct Bridge {
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default = "default_rotation")]
    pub rotation: String,
    #[serde(default = "default_delete_session")]
    pub delete_session: bool,
    #[serde(default)]
    pub session_reuse: bool,
    #[serde(default)]
    pub round_robin_proxy: bool,
}

fn default_port() -> u16 {
    8080
}

fn default_rotation() -> String {
    String::from("sticky")
}

fn default_delete_session() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub settings: Settings,
    pub bridge: Bridge,
    #[serde(default)]
    pub admin_key: String,
}

impl Config {
    pub fn load() -> AppResult<Config> {
        Self::from_path(Path::new(crate::support::consts::CONFIG_FILE))
    }

    pub fn from_path(path: &Path) -> AppResult<Config> {
        let text = std::fs::read_to_string(path)
            .map_err(|err| AppError::io(format!("{} could not be read: {}", path.display(), err)))?;
        serde_json::from_str(&text)
            .map_err(|err| AppError::json(format!("{} is not valid: {}", path.display(), err)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn a_minimal_config_uses_defaults() {
        let dir = std::env::temp_dir().join(format!("wbcfg_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let mut file = std::fs::File::create(&path).unwrap();
        writeln!(
            file,
            r#"{{"settings": {{"sleep_seconds": 60}}, "bridge": {{"port": 9000}}}}"#
        )
        .unwrap();
        let config = Config::from_path(&path).unwrap();
        assert_eq!(config.settings.sleep_seconds, 60);
        assert_eq!(config.bridge.port, 9000);
        assert_eq!(config.bridge.rotation, "sticky");
        assert!(config.bridge.delete_session);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
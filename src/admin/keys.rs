use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use tokio::sync::Mutex;

use crate::support::error::{AppError, AppResult};
use crate::support::log::format::mask_key;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Quota {
    #[serde(default)]
    pub tokens: u64,
    #[serde(default)]
    pub requests: u64,
    #[serde(default)]
    pub used_tokens: u64,
    #[serde(default)]
    pub used_requests: u64,
    #[serde(default = "default_reset")]
    pub reset: String,
    #[serde(default = "default_reset_time")]
    pub reset_time: String,
    #[serde(default)]
    pub last_reset: u64,
}

fn default_reset() -> String {
    String::from("none")
}

fn default_reset_time() -> String {
    String::from("03:00")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Key {
    pub id: String,
    pub secret: String,
    pub name: String,
    pub status: String,
    #[serde(default)]
    pub rpm: u64,
    pub quota: Quota,
    pub created: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Timestamps {
    #[serde(skip)]
    pub window: Vec<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Store {
    pub keys: Vec<Key>,
    #[serde(skip)]
    pub stamps: HashMap<String, Timestamps>,
}

#[derive(Debug, Clone)]
pub struct Ledger {
    pub store: Arc<Mutex<Store>>,
    pub path: std::path::PathBuf,
}

impl Ledger {
    pub fn load(path: &Path) -> AppResult<Self> {
        let store = match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str::<Store>(&text)
                .map_err(|err| AppError::json(format!("keys.json is not valid: {}", err)))?,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Store::default(),
            Err(err) => {
                return Err(AppError::io(format!(
                    "keys.json could not be read: {}",
                    err
                )))
            }
        };
        Ok(Ledger {
            store: Arc::new(Mutex::new(store)),
            path: path.to_path_buf(),
        })
    }

    pub async fn save(&self) -> AppResult<()> {
        let store = self.store.lock().await;
        let text = serde_json::to_string_pretty(&*store)
            .map_err(|err| AppError::json(format!("keys.json could not be written: {}", err)))?;
        std::fs::write(&self.path, text)
            .map_err(|err| AppError::io(format!("keys.json could not be saved: {}", err)))
    }

    pub async fn find(&self, secret: &str) -> Option<Key> {
        let store = self.store.lock().await;
        store
            .keys
            .iter()
            .find(|key| key.secret == secret)
            .cloned()
    }

    pub async fn add(&self, key: Key) -> AppResult<()> {
        let mut store = self.store.lock().await;
        store.keys.push(key);
        drop(store);
        self.save().await
    }

    pub async fn remove(&self, id: &str) -> AppResult<()> {
        let mut store = self.store.lock().await;
        store.keys.retain(|key| key.id != id);
        drop(store);
        self.save().await
    }

    pub async fn set_status(&self, id: &str, status: &str) -> AppResult<()> {
        let mut store = self.store.lock().await;
        for key in store.keys.iter_mut() {
            if key.id == id {
                key.status = status.to_string();
            }
        }
        drop(store);
        self.save().await
    }

    pub async fn topup(&self, id: &str, tokens: u64) -> AppResult<()> {
        let mut store = self.store.lock().await;
        for key in store.keys.iter_mut() {
            if key.id == id {
                key.quota.tokens = key.quota.tokens.saturating_add(tokens);
            }
        }
        drop(store);
        self.save().await
    }

    pub async fn reset_counters(&self, id: &str) -> AppResult<()> {
        let mut store = self.store.lock().await;
        for key in store.keys.iter_mut() {
            if key.id == id {
                key.quota.used_tokens = 0;
                key.quota.used_requests = 0;
                key.quota.last_reset = now_secs();
            }
        }
        drop(store);
        self.save().await
    }
}

pub fn parse_tokens(raw: &str) -> AppResult<u64> {
    let raw = raw.trim().to_uppercase();
    if raw.is_empty() || raw == "UNLIMITED" {
        return Ok(0);
    }
    let (number, mult) = if let Some(rest) = raw.strip_suffix('K') {
        (rest, 1_000u64)
    } else if let Some(rest) = raw.strip_suffix('M') {
        (rest, 1_000_000u64)
    } else if let Some(rest) = raw.strip_suffix('B') {
        (rest, 1_000_000_000u64)
    } else {
        (raw.as_str(), 1u64)
    };
    let value: u64 = number
        .parse()
        .map_err(|_| AppError::config(format!("token amount {} is not a number", raw)))?;
    Ok(value.saturating_mul(mult))
}

pub fn parse_count(raw: &str) -> AppResult<u64> {
    let raw = raw.trim().to_uppercase();
    if raw.is_empty() || raw == "UNLIMITED" {
        return Ok(0);
    }
    raw.parse::<u64>()
        .map_err(|_| AppError::config(format!("count {} is not a number", raw)))
}

pub fn new_secret() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 48];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    let alphabet: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut out = String::with_capacity(48);
    for byte in bytes {
        out.push(alphabet[(byte as usize) % alphabet.len()] as char);
    }
    format!("sk-{}", out)
}

pub fn mask(secret: &str) -> String {
    mask_key(secret)
}

pub fn now_secs() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_amounts_support_suffixes() {
        assert_eq!(parse_tokens("").unwrap(), 0);
        assert_eq!(parse_tokens("100K").unwrap(), 100_000);
        assert_eq!(parse_tokens("5M").unwrap(), 5_000_000);
        assert_eq!(parse_tokens("1B").unwrap(), 1_000_000_000);
        assert_eq!(parse_tokens("500").unwrap(), 500);
    }

    #[test]
    fn a_new_secret_has_a_prefix() {
        let secret = new_secret();
        assert!(secret.starts_with("sk-"));
        assert!(secret.len() > 40);
    }

    #[test]
    fn a_secret_is_masked_at_edges() {
        let masked = mask("sk-abcdefghijklmnopqrstuvwxyz012345");
        assert!(masked.starts_with("sk-abcd"));
        assert!(masked.contains("**"));
    }
}

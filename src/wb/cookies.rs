use serde::Deserialize;
use std::path::Path;

use crate::support::error::{AppError, AppResult};

#[derive(Debug, Clone, Deserialize)]
pub struct CookieEntry {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone)]
pub struct Account {
    pub name: String,
    pub cookie: String,
    pub uid: String,
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: i64,
    pub domain: String,
    pub auth_file: Option<std::path::PathBuf>,
}

impl Account {
    pub fn masked(&self) -> String {
        if self.name.is_empty() {
            String::from("anonymous")
        } else {
            self.name.clone()
        }
    }

    pub fn load_all() -> AppResult<Vec<Account>> {
        let mut accounts = load(Path::new(crate::support::consts::COOKIE_DIR))?;
        for (name, auth, path) in crate::wb::auth::load_all() {
            let label = name
                .trim_start_matches("workbuddy-")
                .trim_end_matches(".json")
                .to_string();
            accounts.push(Account {
                name: if auth.nickname.is_empty() { label } else { auth.nickname },
                cookie: String::new(),
                uid: auth.uid,
                access_token: auth.access_token,
                refresh_token: auth.refresh_token,
                expires_at: auth.expires_at,
                domain: auth.domain,
                auth_file: Some(path),
            });
        }
        Ok(accounts)
    }
}

pub fn load(dir: &Path) -> AppResult<Vec<Account>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => {
            return Err(AppError::io(format!(
                "cookie directory could not be read: {}",
                err
            )))
        }
    };
    let mut accounts = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("");
        if stem.contains(".example") || stem.starts_with("example") {
            continue;
        }
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(_) => continue,
        };
        let raw: Vec<CookieEntry> = match serde_json::from_str(&text) {
            Ok(raw) => raw,
            Err(_) => continue,
        };
        let cookie = raw
            .iter()
            .map(|item| format!("{}={}", item.name, item.value))
            .collect::<Vec<_>>()
            .join("; ");
        if cookie.is_empty() {
            continue;
        }
        let name = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("account")
            .to_string();
        accounts.push(Account {
            access_token: String::new(),
            refresh_token: String::new(),
            expires_at: 0,
            domain: String::new(),
            auth_file: None,
            name,
            cookie,
            uid: String::new(),
        });
    }
    Ok(accounts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_cookie_dir_yields_no_accounts() {
        let dir = Path::new("/nonexistent/cookie/dir");
        assert!(load(dir).unwrap().is_empty());
    }
}

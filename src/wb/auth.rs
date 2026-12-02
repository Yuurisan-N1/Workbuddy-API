use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::net::transport::Transport;
use crate::support::error::{AppError, AppResult};

pub const AUTH_DIR: &str = "auths";
pub const SITE: &str = "https://www.workbuddy.ai";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AuthFile {
    #[serde(default, rename = "accessToken")]
    pub access_token: String,
    #[serde(default, rename = "refreshToken")]
    pub refresh_token: String,
    #[serde(default)]
    pub uid: String,
    #[serde(default)]
    pub nickname: String,
    #[serde(default, rename = "expiresAt")]
    pub expires_at: i64,
    #[serde(default)]
    pub domain: String,
}

pub fn auth_path(name: &str) -> PathBuf {
    Path::new(AUTH_DIR).join(format!("workbuddy-{}.json", name))
}

pub fn save(auth: &AuthFile) -> AppResult<String> {
    let name = if auth.nickname.is_empty() {
        auth.uid.clone()
    } else {
        auth.nickname.clone()
    };
    let name = sanitize(&name);
    let path = auth_path(&name);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let text = serde_json::to_string_pretty(auth)
        .map_err(|err| AppError::json(format!("the auth file could not be written: {}", err)))?;
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, text)
        .map_err(|err| AppError::io(format!("the auth file could not be written: {}", err)))?;
    std::fs::rename(&temp, &path)
        .map_err(|err| AppError::io(format!("the auth file could not be saved: {}", err)))?;
    Ok(path.to_string_lossy().to_string())
}

fn sanitize(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub fn load(path: &std::path::Path) -> AppResult<AuthFile> {
    let text = std::fs::read_to_string(path)
        .map_err(|err| AppError::io(format!("the auth file could not be read: {}", err)))?;
    serde_json::from_str(&text)
        .map_err(|err| AppError::json(format!("the auth file could not be parsed: {}", err)))
}

pub fn load_all() -> Vec<(String, AuthFile, PathBuf)> {
    let mut found = Vec::new();
    let entries = match std::fs::read_dir(AUTH_DIR) {
        Ok(entries) => entries,
        Err(_) => return found,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("")
            .to_string();
        if !name.starts_with("workbuddy-") || !name.ends_with(".json") {
            continue;
        }
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(auth) = serde_json::from_str::<AuthFile>(&text) {
                if !auth.access_token.is_empty() {
                    found.push((name, auth, path.clone()));
                }
            }
        }
    }
    found
}

fn base_headers() -> Vec<(&'static str, String)> {
    vec![
        (
            "user-agent",
            String::from(
                "workbuddy-ai/5.9.4 workbuddy-ai/5.9.4 CLI/2.165.0",
            ),
        ),
        ("content-type", String::from("application/json")),
        ("origin", SITE.to_string()),
        ("referer", format!("{}/", SITE)),
        ("x-product", String::from("SaaS")),
        ("x-custom-channel-id", String::from("codebuddy")),
    ]
}

pub async fn start_login(transport: &Transport) -> AppResult<(String, String)> {
    let response = transport
        .request(
            "POST",
            &format!("{}/v2/plugin/auth/state?platform=workbuddy-ai", SITE),
            &base_headers(),
            Some("{}"),
            60,
        )
        .await?;
    if response.status != 200 {
        return Err(AppError::upstream(format!(
            "the login state request was refused by the server with status {}",
            response.status
        )));
    }
    let value: serde_json::Value = serde_json::from_str(&response.body)
        .map_err(|err| AppError::json(format!("the login state reply is not valid: {}", err)))?;
    let state = find_string(&value, "state")
        .ok_or_else(|| AppError::upstream(String::from("the login state reply has no state")))?;
    let url = find_string(&value, "authUrl")
        .ok_or_else(|| AppError::upstream(String::from("the login state reply has no auth link")))?;
    Ok((state, url))
}

pub async fn poll_login(transport: &Transport, state: &str) -> AppResult<AuthFile> {
    let response = transport
        .request(
            "GET",
            &format!("{}/v2/plugin/auth/token?state={}", SITE, state),
            &base_headers(),
            None,
            60,
        )
        .await?;
    let value: serde_json::Value = serde_json::from_str(&response.body)
        .map_err(|err| AppError::json(format!("the login token reply is not valid: {}", err)))?;
    let code = find_number(&value, "code").unwrap_or(0);
    if code != 0 {
        return Err(AppError::upstream(format!(
            "the login is not finished yet and the server returned code {}",
            code
        )));
    }
    let mut auth = AuthFile {
        access_token: find_string(&value, "accessToken").unwrap_or_default(),
        refresh_token: find_string(&value, "refreshToken").unwrap_or_default(),
        uid: find_string(&value, "uid").unwrap_or_default(),
        nickname: find_string(&value, "nickname").unwrap_or_default(),
        expires_at: 0,
        domain: find_string(&value, "domain").unwrap_or_default(),
    };
    if let Some(expires_in) = find_number(&value, "expiresIn") {
        if expires_in > 0 && expires_in < 315_360_000 {
            auth.expires_at = now_secs() + expires_in;
        }
    }
    if auth.access_token.is_empty() {
        return Err(AppError::upstream(String::from(
            "the login token bundle has no access token and the account must log in again",
        )));
    }
    if auth.expires_at == 0 {
        auth.expires_at = jwt_expiry(&auth.access_token).unwrap_or(0);
    }
    if auth.uid.is_empty() {
        auth.uid = jwt_uid(&auth.access_token).unwrap_or_default();
    }
    if let Ok(account) = fetch_account(transport, &auth).await {
        if !account.nickname.is_empty() {
            auth.nickname = account.nickname;
        }
        if !account.uid.is_empty() && auth.uid.is_empty() {
            auth.uid = account.uid;
        }
    }
    Ok(auth)
}

async fn fetch_account(transport: &Transport, auth: &AuthFile) -> AppResult<AuthFile> {
    let mut headers = base_headers();
    headers.push(("authorization", format!("Bearer {}", auth.access_token)));
    if !auth.uid.is_empty() {
        headers.push(("x-user-id", auth.uid.clone()));
    }
    let response = transport
        .request(
            "GET",
            &format!("{}/v2/plugin/auth/account", SITE),
            &headers,
            None,
            60,
        )
        .await?;
    if response.status != 200 {
        return Err(AppError::upstream(format!(
            "the account lookup after login was refused with status {}",
            response.status
        )));
    }
    let value: serde_json::Value = serde_json::from_str(&response.body)
        .map_err(|err| AppError::json(format!("the account reply is not valid: {}", err)))?;
    Ok(AuthFile {
        uid: find_string(&value, "uid").unwrap_or_default(),
        nickname: find_string(&value, "nickname")
            .or_else(|| find_string(&value, "nickName"))
            .unwrap_or_default(),
        ..Default::default()
    })
}

pub fn needs_refresh(auth: &AuthFile) -> bool {
    if auth.refresh_token.is_empty() {
        return false;
    }
    auth.expires_at > 0 && auth.expires_at - now_secs() < 3600
}

pub async fn refresh(transport: &Transport, auth: &mut AuthFile) -> AppResult<()> {
    let mut headers = base_headers();
    headers.push(("x-refresh-token", auth.refresh_token.clone()));
    headers.push(("x-auth-refresh-source", String::from("plugin")));
    if !auth.access_token.is_empty() {
        headers.push(("authorization", format!("Bearer {}", auth.access_token)));
    } else {
        headers.push(("x-no-authorization", String::from("true")));
    }
    if !auth.uid.is_empty() {
        headers.push(("x-user-id", auth.uid.clone()));
    }
    let domain = if auth.domain.is_empty() {
        String::from("www.workbuddy.ai")
    } else {
        auth.domain.clone()
    };
    headers.push(("x-domain", domain));
    let response = transport
        .request(
            "POST",
            &format!("{}/v2/plugin/auth/token/refresh", SITE),
            &headers,
            Some("{}"),
            60,
        )
        .await?;
    if response.status != 200 {
        return Err(AppError::upstream(format!(
            "the token refresh was refused with status {} and a new login is required",
            response.status
        )));
    }
    let value: serde_json::Value = serde_json::from_str(&response.body)
        .map_err(|err| AppError::json(format!("the refresh reply is not valid: {}", err)))?;
    let new_access = find_string(&value, "accessToken").unwrap_or_default();
    if new_access.is_empty() {
        return Err(AppError::upstream(String::from(
            "the refresh reply has no access token and a new login is required",
        )));
    }
    auth.access_token = new_access;
    if let Some(token) = find_string(&value, "refreshToken") {
        if !token.is_empty() {
            auth.refresh_token = token;
        }
    }
    if let Some(domain) = find_string(&value, "domain") {
        if !domain.is_empty() {
            auth.domain = domain;
        }
    }
    match find_number(&value, "expiresIn") {
        Some(expires_in) if expires_in > 0 && expires_in < 315_360_000 => {
            auth.expires_at = now_secs() + expires_in;
        }
        _ => {}
    }
    Ok(())
}

pub fn find_string(value: &serde_json::Value, key: &str) -> Option<String> {
    match value {
        serde_json::Value::Object(map) => {
            if let Some(found) = map.get(key) {
                if let Some(text) = found.as_str() {
                    if !text.is_empty() {
                        return Some(text.to_string());
                    }
                }
            }
            map.values().find_map(|item| find_string(item, key))
        }
        serde_json::Value::Array(items) => items.iter().find_map(|item| find_string(item, key)),
        _ => None,
    }
}

pub fn find_number(value: &serde_json::Value, key: &str) -> Option<i64> {
    match value {
        serde_json::Value::Object(map) => {
            if let Some(found) = map.get(key) {
                if let Some(number) = found.as_i64() {
                    return Some(number);
                }
            }
            map.values().find_map(|item| find_number(item, key))
        }
        serde_json::Value::Array(items) => items.iter().find_map(|item| find_number(item, key)),
        _ => None,
    }
}

pub fn jwt_expiry(token: &str) -> Option<i64> {
    let payload = token.split('.').nth(1)?;
    let decoded = base64_url_decode(payload)?;
    let value: serde_json::Value = serde_json::from_slice(&decoded).ok()?;
    value.get("exp")?.as_i64()
}

pub fn jwt_uid(token: &str) -> Option<String> {
    let payload = token.split('.').nth(1)?;
    let decoded = base64_url_decode(payload)?;
    let value: serde_json::Value = serde_json::from_slice(&decoded).ok()?;
    find_string(&value, "uid")
        .or_else(|| find_string(&value, "userId"))
        .or_else(|| find_string(&value, "sub"))
}

pub fn base64_url_decode(input: &str) -> Option<Vec<u8>> {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut output = Vec::new();
    let mut buffer = 0u32;
    let mut bits = 0u32;
    for character in input.bytes() {
        if character == b'=' {
            break;
        }
        let value = if character == b'-' {
            62
        } else if character == b'_' {
            63
        } else {
            TABLE.iter().position(|t| *t == character)? as u32
        };
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            output.push(((buffer >> bits) & 0xFF) as u8);
        }
    }
    Some(output)
}

pub fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

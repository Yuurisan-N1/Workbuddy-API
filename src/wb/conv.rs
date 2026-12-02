use serde::Deserialize;
use serde_json::json;

use crate::net::transport::Transport;
use crate::support::error::{AppError, AppResult};

#[derive(Debug, Clone, Deserialize)]
pub struct Session {
    pub link: String,
    pub token: String,
    #[serde(rename = "sessionId")]
    pub session_id: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Conversation {
    pub session: Session,
}

fn bearer(token: &str) -> String {
    if token.is_empty() {
        String::new()
    } else {
        format!("Bearer {}", token)
    }
}

pub fn build_body(prompt: &str, model: &str) -> serde_json::Value {
    json!({
        "prompt": prompt,
        "model": model,
        "conversationOrigin": "agents",
        "addonSelection": {
            "version": 1,
            "welcomeMode": "working",
            "interactionMode": "craft"
        },
        "plugins": [
            {"name": "welcomemode-work", "marketplace": "workbuddy-builtin"},
            {"name": "interactionmode-craft", "marketplace": "workbuddy-builtin"},
            {"name": "prompt-common", "marketplace": "workbuddy-builtin"}
        ],
        "extraInfo": {
            "clientCreateRequestId": format!("cloud-create-{}", uuid_v4()),
            "traceId": uuid_v4()
        }
    })
}

pub fn uuid_v4() -> String {
    let mut bytes = [0u8; 16];
    getrandom(&mut bytes);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3],
        bytes[4], bytes[5], bytes[6], bytes[7],
        bytes[8], bytes[9], bytes[10], bytes[11],
        bytes[12], bytes[13], bytes[14], bytes[15]
    )
}

fn getrandom(bytes: &mut [u8]) {
    use rand::RngCore;
    rand::rngs::OsRng.fill_bytes(bytes);
}

pub async fn resolve_uid(transport: &Transport, cookie: &str, token: &str) -> AppResult<String> {
    let body = build_body("ping", "deepseek-v4.1-flash");
    let response = transport
        .request(
            "POST",
            "https://www.workbuddy.ai/console/as/conversations/",
            &[
                ("cookie", cookie.to_string()),
                ("authorization", bearer(token)),
                ("content-type", String::from("application/json")),
                ("origin", String::from("https://www.workbuddy.ai")),
                ("referer", String::from("https://www.workbuddy.ai/app")),
            ],
            Some(&body.to_string()),
            60,
        )
        .await?;
    if response.status != 200 {
        return Err(AppError::upstream(format!(
            "account lookup was refused by the protection layer with status {}",
            response.status
        )));
    }
    let value: serde_json::Value = serde_json::from_str(&response.body)
        .map_err(|err| AppError::json(format!("account reply is not valid: {}", err)))?;
    let data = value
        .get("data")
        .ok_or_else(|| AppError::upstream(String::from("account reply has no data field")))?;
    let uid = data
        .get("userId")
        .and_then(|uid| uid.as_str())
        .ok_or_else(|| AppError::upstream(String::from("account reply has no userId field")))?
        .to_string();
    let session_id = data
        .get("session")
        .and_then(|session| session.get("sessionId"))
        .and_then(|sid| sid.as_str())
        .unwrap_or("");
    if !session_id.is_empty() {
        let _ = delete(transport, cookie, "", &uid, session_id).await;
    }
    Ok(uid)
}

pub async fn create(
    transport: &Transport,
    cookie: &str,
    token: &str,
    user_id: &str,
    prompt: &str,
    model: &str,
) -> AppResult<Conversation> {
    let body = build_body(prompt, model).to_string();
    let response = transport
        .request(
            "POST",
            "https://www.workbuddy.ai/console/as/conversations/",
            &[
                ("cookie", cookie.to_string()),
                ("authorization", bearer(token)),
                ("x-user-id", user_id.to_string()),
                ("content-type", String::from("application/json")),
                ("origin", String::from("https://www.workbuddy.ai")),
                ("referer", String::from("https://www.workbuddy.ai/app")),
            ],
            Some(&body),
            120,
        )
        .await?;
    if response.status != 200 {
        return Err(AppError::upstream(format!(
            "conversation create was refused by the protection layer with status {}",
            response.status
        )));
    }
    let value: serde_json::Value = serde_json::from_str(&response.body)
        .map_err(|err| AppError::json(format!("conversation reply is not valid: {}", err)))?;
    let data = value
        .get("data")
        .ok_or_else(|| AppError::upstream(String::from("conversation reply has no data field")))?;
    let conv: Conversation = serde_json::from_value(data.clone()).map_err(|err| {
        AppError::json(format!("conversation session could not be parsed: {}", err))
    })?;
    Ok(conv)
}

pub async fn status(
    transport: &Transport,
    cookie: &str,
    token: &str,
    user_id: &str,
    session_id: &str,
) -> AppResult<String> {
    let body = transport
        .request(
            "GET",
            &format!("https://www.workbuddy.ai/console/as/conversations/{}", session_id),
            &[
                ("cookie", cookie.to_string()),
                ("authorization", bearer(token)),
                ("x-user-id", user_id.to_string()),
                ("accept", String::from("*/*")),
                ("accept-language", String::from("en-US,en;q=0.9")),
                ("origin", String::from("https://www.workbuddy.ai")),
                ("referer", String::from("https://www.workbuddy.ai/app")),
                ("user-agent", String::from("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")),
                ("sec-fetch-dest", String::from("empty")),
                ("sec-fetch-mode", String::from("cors")),
                ("sec-fetch-site", String::from("same-origin")),
            ],
            None,
            30,
        )
        .await?;
    let value: serde_json::Value = serde_json::from_str(&body.body)
        .map_err(|err| AppError::json(format!("conversation status reply is not valid: {}", err)))?;
    Ok(crate::wb::auth::find_string(&value, "status").unwrap_or_default())
}

pub async fn delete(
    transport: &Transport,
    cookie: &str,
    token: &str,
    user_id: &str,
    session_id: &str,
) -> AppResult<()> {
    let _ = transport
        .request(
            "POST",
            &format!(
                "https://www.workbuddy.ai/console/as/conversations/{}/delete",
                session_id
            ),
            &[
                ("cookie", cookie.to_string()),
                ("authorization", bearer(token)),
                ("x-user-id", user_id.to_string()),
                ("content-type", String::from("application/json")),
                ("origin", String::from("https://www.workbuddy.ai")),
                ("referer", String::from("https://www.workbuddy.ai/app")),
                ("user-agent", String::from("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")),
                ("accept", String::from("*/*")),
                ("accept-language", String::from("en-US,en;q=0.9")),
                ("sec-fetch-dest", String::from("empty")),
                ("sec-fetch-mode", String::from("cors")),
                ("sec-fetch-site", String::from("same-origin")),            ],
            Some("{}"),
            60,
        )
        .await?;
    Ok(())
}

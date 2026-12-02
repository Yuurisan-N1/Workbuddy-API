use serde_json::{json, Value};
use tokio::sync::mpsc;

use crate::net::transport::Transport;
use crate::support::error::{AppError, AppResult};

const CHAT_URL: &str = "https://www.workbuddy.ai/v2/chat/completions";

pub fn build_body(
    model: &str,
    stream: bool,
    messages: &[Value],
    tools: Option<&Value>,
    tool_choice: Option<&Value>,
    temperature: Option<&Value>,
    max_tokens: Option<&Value>,
) -> Value {
    let mut body = json!({
        "model": model,
        "messages": messages,
        "stream": stream,
    });
    if let Some(tools) = tools {
        body["tools"] = tools.clone();
    }
    if let Some(choice) = tool_choice {
        body["tool_choice"] = choice.clone();
    }
    if let Some(value) = temperature {
        body["temperature"] = value.clone();
    }
    if let Some(value) = max_tokens {
        body["max_tokens"] = value.clone();
    }
    body
}

pub fn normalize_messages(messages: &[Value]) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for message in messages {
        let mut item = json!({
            "role": message.get("role").cloned().unwrap_or(json!("user")),
            "content": message.get("content").cloned().unwrap_or(json!(null)),
        });
        if let Some(calls) = message.get("tool_calls") {
            item["tool_calls"] = calls.clone();
        }
        if let Some(name) = message.get("name") {
            item["name"] = name.clone();
        }
        out.push(item);
    }
    let first_is_system = out
        .first()
        .and_then(|item| item.get("role"))
        .and_then(|role| role.as_str())
        == Some("system");
    if !first_is_system {
        out.insert(
            0,
            json!({
                "role": "system",
                "content": "You are WorkBuddy, a helpful assistant. Follow the tools the client declared and answer with their results."
            }),
        );
    }
    out
}

pub async fn connect(
    transport: &Transport,
    token: &str,
    cookie: &str,
    body: &str,
) -> AppResult<(u16, mpsc::UnboundedReceiver<String>)> {
    let mut headers = vec![
        ("authorization", format!("Bearer {}", token)),
        ("content-type", String::from("application/json")),
        ("accept", String::from("application/json")),
        ("x-product", String::from("SaaS")),
        ("x-requested-with", String::from("XMLHttpRequest")),
        ("x-codebuddy-request", String::from("1")),
        (
            "user-agent",
            String::from("WorkBuddy/5.9.4 workbuddy-ai/5.9.4 CLI/2.165.0"),
        ),
    ];
    if !cookie.is_empty() {
        headers.push(("cookie", cookie.to_string()));
    }
    let (status, _, rx) = transport
        .stream("POST", CHAT_URL, &headers, Some(body), 600)
        .await?;
    Ok((status, rx))
}

pub struct Chunk {
    pub content: String,
    pub reasoning: String,
    pub tool_calls: Option<Value>,
    pub finish: Option<String>,
    pub done: bool,
}

pub fn parse_chunk(line: &str) -> Option<Chunk> {
    let data = line.strip_prefix("data:")?.trim();
    if data.is_empty() {
        return None;
    }
    if data == "[DONE]" {
        return Some(Chunk {
            content: String::new(),
            reasoning: String::new(),
            tool_calls: None,
            finish: None,
            done: true,
        });
    }
    let value: Value = serde_json::from_str(data).ok()?;
    let choice = value
        .get("choices")
        .and_then(|list| list.as_array())
        .and_then(|list| list.first())
        .cloned()
        ?;
    let delta = choice.get("delta").cloned().unwrap_or(Value::Null);
    let content = delta
        .get("content")
        .and_then(|item| item.as_str())
        .unwrap_or("")
        .to_string();
    let reasoning = delta
        .get("reasoning_content")
        .and_then(|item| item.as_str())
        .or_else(|| delta.get("reasoning").and_then(|item| item.as_str()))
        .unwrap_or("")
        .to_string();
    let tool_calls = delta.get("tool_calls").cloned().filter(|item| !item.is_null());
    let finish = choice
        .get("finish_reason")
        .and_then(|item| item.as_str())
        .map(|item| item.to_string());
    Some(Chunk {
        content,
        reasoning,
        tool_calls,
        finish,
        done: false,
    })
}

pub fn status_error(status: u16) -> Option<AppError> {
    match status {
        200..=299 => None,
        code => Some(AppError::upstream(format!(
            "the chat api answered with status {} and refused the turn",
            code
        ))),
    }
}

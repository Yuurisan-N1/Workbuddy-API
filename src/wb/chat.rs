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
        if message.get("role").and_then(|role| role.as_str()) == Some("developer") {
            item["role"] = json!("system");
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
    for message in out.iter_mut().rev() {
        if message.get("role").and_then(|role| role.as_str()) == Some("user") {
            message["agent"] = json!("cli");
            message["startsNewUserRequest"] = json!(true);
            break;
        }
    }
    out
}

pub async fn connect(
    transport: &Transport,
    token: &str,
    uid: &str,
    body: &str,
) -> AppResult<(u16, mpsc::UnboundedReceiver<String>)> {
    let conv_id = time_ordered_uuid();
    let acp_conn = time_ordered_uuid();
    let message_id = random_hex(32);
    let trace_id = random_hex(32);
    let span_id: String = random_hex(16);
    let parent_span_id: String = random_hex(16);

    let headers = vec![
        ("x-bridge-bare", String::from("1")),
        ("content-type", String::from("application/json")),
        ("accept", String::from("application/json")),
        ("authorization", format!("Bearer {}", token)),
        (
            "user-agent",
            String::from("WorkBuddy/5.9.4 workbuddy-ai/5.9.4 CLI/2.165.0"),
        ),
        ("x-product", String::from("SaaS")),
        ("x-requested-with", String::from("XMLHttpRequest")),
        ("x-codebuddy-request", String::from("1")),
        ("x-agent-runtime", String::from("local-agent")),
        ("x-agent-type", String::from("main")),
        ("x-agent-intent", String::from("craft")),
        ("x-private-data", String::from("true")),
        ("x-user-id", uid.to_string()),
        ("x-domain", String::from("www.workbuddy.ai")),
        ("x-agent-purpose", String::from("conversation")),
        ("x-ide-name", String::from("WorkBuddy")),
        ("x-ide-type", String::from("WorkBuddy")),
        ("x-ide-version", String::from("5.9.4")),
        ("x-conversation-id", conv_id.clone()),
        ("x-conversation-request-id", message_id.clone()),
        ("x-conversation-message-id", message_id.clone()),
        ("x-request-id", message_id.clone()),
        ("x-root-request-id", message_id.clone()),
        ("x-trace-id", trace_id.clone()),
        ("x-b3-traceid", trace_id.clone()),
        ("x-b3-spanid", span_id.clone()),
        ("x-b3-parentspanid", parent_span_id.clone()),
        ("x-b3-sampled", String::from("1")),
        ("b3", format!("{}-{}-1-{}", trace_id, span_id, parent_span_id)),
        ("traceparent", format!("00-{}-{}-01", trace_id, span_id)),
        ("acp-connection-id", acp_conn),
        (
            "x-stainless-lang",
            String::from("js"),
        ),
        ("x-stainless-package-version", String::from("6.25.0")),
        ("x-stainless-os", String::from("Windows")),
        ("x-stainless-arch", String::from("x64")),
        ("x-stainless-runtime", String::from("node")),
        ("x-stainless-runtime-version", String::from("v22.21.1")),
        ("x-stainless-retry-count", String::from("0")),
        (
            "baggage",
            format!(
                "buddyId=,buddyName=,codebuddy.session_id={},codebuddy.conversation_request_id={}",
                conv_id, message_id
            ),
        ),
    ];
    let (status, _, rx) = transport
        .stream("POST", CHAT_URL, &headers, Some(body), 600)
        .await?;
    Ok((status, rx))
}

fn time_ordered_uuid() -> String {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_millis())
        .unwrap_or(0);
    let rand_hex = crate::wb::conv::uuid_v4().replace('-', "");
    let mut full = format!("{:012x}{}", ms, rand_hex);
    full.truncate(32);
    format!(
        "{}-{}-7{}-{}-{}",
        &full[0..8],
        &full[8..12],
        &full[12..15],
        &full[15..19],
        &full[19..31]
    )
}

fn random_hex(length: usize) -> String {
    let source = crate::wb::conv::uuid_v4().replace('-', "");
    let source = format!("{}{}", source, crate::wb::conv::uuid_v4().replace('-', ""));
    source.chars().take(length).collect()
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
        .cloned()?;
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

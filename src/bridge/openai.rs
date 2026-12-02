use serde::Deserialize;
use serde_json::json;

#[derive(Debug, Clone, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: serde_json::Value,
    #[serde(default)]
    pub tool_calls: Option<serde_json::Value>,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChatRequest {
    pub model: String,
    #[serde(default)]
    pub messages: Vec<ChatMessage>,
    #[serde(default)]
    pub stream: bool,
    #[serde(default)]
    pub tools: Option<serde_json::Value>,
    #[serde(default)]
    pub tool_choice: Option<serde_json::Value>,
    #[serde(default)]
    pub temperature: Option<serde_json::Value>,
    #[serde(default)]
    pub max_tokens: Option<serde_json::Value>,
}

pub fn clean_note(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() || ch == ' ' || ch == '.' || ch == ',' || ch == ':' {
            out.push(ch);
        } else {
            out.push(' ');
        }
    }
    let mut compact = String::new();
    let mut last_space = false;
    for ch in out.chars() {
        if ch == ' ' {
            if !last_space {
                compact.push(' ');
            }
            last_space = true;
        } else {
            compact.push(ch);
            last_space = false;
        }
    }
    let trimmed = compact.trim();
    trimmed.chars().take(300).collect()
}

pub fn extract_text(content: &serde_json::Value) -> String {
    match content {
        serde_json::Value::String(text) => text.clone(),
        serde_json::Value::Array(parts) => {
            let mut out = String::new();
            for part in parts {
                if let Some(text) = part.get("text").and_then(|t| t.as_str()) {
                    out.push_str(text);
                    out.push('\n');
                }
            }
            out
        }
        _ => String::new(),
    }
}

pub fn build_blocks(messages: &[ChatMessage]) -> Vec<serde_json::Value> {
    let mut blocks = Vec::new();
    for message in messages {
        if let serde_json::Value::Array(parts) = &message.content {
            for part in parts {
                if let Some(text) = part.get("text").and_then(|t| t.as_str()) {
                    blocks.push(json!({"type": "text", "text": text}));
                }
                if let Some(url) = part
                    .get("image_url")
                    .and_then(|image| image.get("url"))
                    .and_then(|url| url.as_str())
                {
                    if let Some((mime, data)) = decode_image(url) {
                        blocks.push(json!({"type": "image", "mimeType": mime, "data": data}));
                    }
                }
            }
        }
    }
    blocks
}

pub fn decode_image(url: &str) -> Option<(&'static str, String)> {
    let raw = url.strip_prefix("data:")?;
    let (head, data) = raw.split_once(',')?;
    let mime = head.split(';').next().unwrap_or("image/png");
    let mime = match mime {
        "image/jpeg" => "image/jpeg",
        "image/webp" => "image/webp",
        "image/gif" => "image/gif",
        _ => "image/png",
    };
    Some((mime, data.to_string()))
}

pub fn tools_block(tools: &serde_json::Value) -> String {
    let schema = tools.to_string();
    let instruction = concat!(
        "when a tool call is needed, reply with exactly one JSON object and nothing else: ",
        r#"{"tool_calls": [{"id": "call_1", "type": "function", "function": {"name": "the tool name", "arguments": "a JSON encoded string of the arguments"}}]}"#,
        ". when no tool call is needed, reply normally in plain text."
    );
    json!({"tools": schema, "protocol": instruction}).to_string()
}

pub fn detect_tool_calls(text: &str) -> Option<Vec<serde_json::Value>> {
    let trimmed = text.trim();
    let candidate = if trimmed.starts_with('{') {
        trimmed.to_string()
    } else {
        let start = trimmed.find("{\"tool_calls\"}")?;
        trimmed[start..].to_string()
    };
    let mut depth = 0i32;
    let mut end = None;
    for (index, character) in candidate.char_indices() {
        match character {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end = Some(index + 1);
                    break;
                }
            }
            _ => {}
        }
    }
    let end = end?;
    let value: serde_json::Value = serde_json::from_str(&candidate[..end]).ok()?;
    let calls = value.get("tool_calls")?.as_array()?.clone();
    if calls.is_empty() {
        None
    } else {
        Some(calls)
    }
}

pub fn build_prompt(messages: &[ChatMessage]) -> String {
    let mut parts = Vec::new();
    for message in messages {
        let text = extract_text(&message.content);
        if text.is_empty() {
            continue;
        }
        match message.role.as_str() {
            "system" => parts.push(format!("System instruction: {}", text)),
            "user" => parts.push(text),
            "assistant" => parts.push(format!("Assistant: {}", text)),
            "tool" => parts.push(format!("Tool result received: {}", text)),
            _ => parts.push(text),
        }
    }
    parts.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn prompt_is_built_from_roles() {
        let messages = vec![
            ChatMessage {
                role: "system".into(),
                content: json!("You are helpful"),
                tool_calls: None,
                name: None,
            },
            ChatMessage {
                role: "user".into(),
                content: json!("Hello"),
                tool_calls: None,
                name: None,
            },
        ];
        let prompt = build_prompt(&messages);
        assert!(prompt.contains("System instruction"));
        assert!(prompt.contains("Hello"));
    }

    #[test]
    fn text_is_extracted_from_parts() {
        let content = json!([
            {"type": "text", "text": "first"},
            {"type": "text", "text": "second"}
        ]);
        assert_eq!(extract_text(&content), "first\nsecond\n");
    }
}
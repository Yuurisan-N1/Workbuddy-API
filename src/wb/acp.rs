use serde_json::{json, Value};
use tokio::sync::mpsc;

use crate::net::transport::Transport;
use crate::support::error::{AppError, AppResult};

const ACP_CONN_HEADER: &str = "acp-connection-id";
const ACP_ACCEPT: &str = "application/json, text/event-stream";

pub struct AcpClient {
    transport: Transport,
    link: String,
    token: String,
    session_id: String,
    conn_id: String,
}

pub async fn connect(
    transport: &Transport,
    link: &str,
    token: &str,
    session_id: &str,
) -> AppResult<(AcpClient, mpsc::UnboundedReceiver<String>)> {
    let client = transport.clone();

    let (status, headers, rx) = client
        .stream(
            "GET",
            link,
            &[
                ("authorization", format!("Bearer {}", token)),
                ("accept", String::from("text/event-stream")),
                ("x-teams-mode", String::from("true")),
                ("origin", String::from("https://www.workbuddy.ai")),
                ("referer", String::from("https://www.workbuddy.ai/")),
            ],
            None,
            600,
        )
        .await?;

    let conn_id = headers.get(ACP_CONN_HEADER).cloned().ok_or_else(|| {
        AppError::upstream(String::from("the acp stream did not send a connection id"))
    })?;
    let _ = status;

    Ok((
        AcpClient {
            transport: client,
            link: link.to_string(),
            token: token.to_string(),
            session_id: session_id.to_string(),
            conn_id,
        },
        rx,
    ))
}

impl AcpClient {
    pub async fn handshake(&self, model: &str) -> AppResult<()> {
        self.post(
            "0",
            "initialize",
            json!({
                "protocolVersion": 1,
                "clientCapabilities": {
                    "fs": {"readTextFile": false, "writeTextFile": false},
                    "_meta": {
                        "codebuddy.ai": {
                            "question": true,
                            "terminalOutput": true,
                            "terminalOutputChunk": true
                        },
                        "workbuddy.desktop": {"detailedCheckpoint": true}
                    },
                    "elicitation": {"form": {}}
                }
            }),
        )
        .await?;
        self.post("1", "session/new", json!({"cwd": "/workspace", "mcpServers": []}))
            .await?;
        self.post(
            "2",
            "session/set_mode",
            json!({"sessionId": self.session_id, "modeId": "default"}),
        )
        .await?;
        self.post(
            "3",
            "session/set_model",
            json!({"sessionId": self.session_id, "modelId": model}),
        )
        .await?;
        Ok(())
    }

    pub async fn prompt(&self, text: &str, blocks: Vec<serde_json::Value>, model: &str) -> AppResult<()> {
        let blocks = if blocks.is_empty() {
            vec![json!({"type": "text", "text": text})]
        } else {
            blocks
        };
        let conversation_request_id = uuid7_hex();
        let client_message_id = uuid7_dashed();
        let request_id = uuid7_dashed();
        let trace = crate::wb::conv::uuid_v4().replace('-', "");
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        let params = json!({
            "sessionId": self.session_id,
            "prompt": blocks.clone(),
            "_meta": {
                "codebuddy.ai": {
                    "extra": {"sourceContentBlocks": blocks},
                    "skillRecommend": {
                        "inputAttemptId": "", "recommendId": "", "skillId": "",
                        "expertId": "", "skillCount": 0, "totalCount": 0
                    },
                    "traceparent": format!("00-{}-0332d9008407cccf-01", trace),
                    "colorScheme": "light",
                    "traceId": trace,
                    "requestId": trace,
                    "promptRequestId": trace,
                    "clientSendTime": now,
                    "conversationId": self.session_id,
                    "model": model,
                    "mode": "craft",
                    "requestModelId": model,
                    "expertId": ""
                },
                "codebuddy.ai/conversationRequestId": conversation_request_id,
                "codebuddy.ai/clientMessageId": client_message_id,
                "codebuddy.ai/requestId": request_id,
                "codebuddy.ai/traceId": trace,
                "codebuddy.ai/latencyMetadata": {
                    "session_id": self.session_id,
                    "session_start_time": now
                }
            }
        });
        let body = json!({
            "jsonrpc": "2.0",
            "id": "4",
            "method": "session/prompt",
            "params": params
        });
        let transport = self.transport.clone();
        let link = self.link.clone();
        let token = self.token.clone();
        let conn_id = self.conn_id.clone();
        let payload = body.to_string();
        tokio::spawn(async move {
            let _ = transport
                .request(
                    "POST",
                    &link,
                    &[
                        ("authorization", format!("Bearer {}", token)),
                        (ACP_CONN_HEADER, conn_id),
                        ("accept", String::from(ACP_ACCEPT)),
                        ("content-type", String::from("application/json")),
                        ("origin", String::from("https://www.workbuddy.ai")),
                        ("referer", String::from("https://www.workbuddy.ai/")),
                        ("x-teams-mode", String::from("true")),
                    ],
                    Some(&payload),
                    600,
                )
                .await;
        });
        Ok(())
    }

    pub async fn destroy(&self) {
        let _ = self
            .transport
            .request(
                "DELETE",
                &self.link,
                &[
                    ("authorization", format!("Bearer {}", self.token)),
                    (ACP_CONN_HEADER, self.conn_id.clone()),
                ],
                None,
                30,
            )
            .await;
    }

    async fn post(&self, id: &str, method: &str, params: Value) -> AppResult<()> {
        let body = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        });
        let response = self
            .transport
            .request(
                "POST",
                &self.link,
                &[
                    ("authorization", format!("Bearer {}", self.token)),
                    (ACP_CONN_HEADER, self.conn_id.clone()),
                    ("accept", String::from(ACP_ACCEPT)),
                    ("content-type", String::from("application/json")),
                    ("origin", String::from("https://www.workbuddy.ai")),
                    ("referer", String::from("https://www.workbuddy.ai/")),
                    ("x-teams-mode", String::from("true")),
                ],
                Some(&body.to_string()),
                300,
            )
            .await?;
        if response.status != 200 && response.status != 202 {
            return Err(AppError::upstream(format!(
                "acp {} was refused with status {}",
                method, response.status
            )));
        }
        Ok(())
    }
}

fn uuid7_hex() -> String {
    uuid7_dashed().replace('-', "")
}

fn uuid7_dashed() -> String {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let rand = crate::wb::conv::uuid_v4().replace('-', "");
    let r: Vec<char> = rand.chars().collect();
    let hi = ((ms >> 16) & 0xffff_ffff) as u32;
    let lo = (ms & 0xffff) as u16;
    let a: String = r[0..3].iter().collect();
    let b: String = r[3..6].iter().collect();
    let c: String = r[6..18].iter().collect();
    format!("{:08x}-{:04x}-7{}-8{}-{}", hi, lo, a, b, c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_uuid7_hex_has_32_characters() {
        let value = uuid7_hex();
        assert_eq!(value.len(), 32);
        assert!(value.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn a_uuid7_dashed_has_dashes() {
        let value = uuid7_dashed();
        assert_eq!(value.len(), 36);
        assert_eq!(value.chars().filter(|c| *c == '-').count(), 4);
    }
}

use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures::channel::mpsc::UnboundedSender;

use serde_json::json;
use tower_http::cors::CorsLayer;

use crate::admin::keys::{self, Ledger};
use crate::bridge::openai::{self, ChatRequest};
use crate::bridge::rotator::{Rotation, Rotator};
use crate::net::transport::Transport;
use crate::support::error::AppError;
use crate::support::log::{lg, lr, ly};
use crate::wb::acp;
use crate::wb::chat;
use crate::wb::cookies::Account;
use crate::wb::conv::{self, uuid_v4};
use crate::wb::models;

pub type ModelCache = Arc<tokio::sync::Mutex<Option<(u64, Vec<models::Model>)>>>;

#[derive(Clone)]
pub struct BridgeState {
    pub accounts: Arc<Vec<Account>>,
    pub rotation: Rotation,
    pub delete_session: bool,
    pub ledger: Ledger,
    pub rotator: Arc<Rotator>,
    pub transport: Transport,
    pub model_cache: ModelCache,
    pub turn_gate: Arc<tokio::sync::Mutex<()>>,
    pub cooldowns: Arc<tokio::sync::Mutex<std::collections::HashMap<String, i64>>>,
    pub sessions: Arc<tokio::sync::Mutex<std::collections::HashMap<String, crate::wb::conv::Conversation>>>,
    pub session_reuse: bool,
    pub auth_runtime: Arc<tokio::sync::Mutex<std::collections::HashMap<String, crate::wb::auth::AuthFile>>>,
    pub proxy_pool: Arc<Vec<String>>,
    pub proxy_counter: Arc<std::sync::atomic::AtomicUsize>,
    pub round_robin_proxy: bool,
    pub admin_key: String,
}

pub fn router(state: BridgeState) -> Router {
    Router::new()
        .route("/v1/chat/completions", post(chat_completions))
        .route("/v1/models", get(list_models))
        .route("/", get(root))
        .route("/admin/accounts", get(oauth_accounts))
        .route("/admin/oauth/start", post(oauth_start))
        .route("/admin/oauth/poll", post(oauth_poll))
        .route("/admin/oauth/cancel", post(oauth_cancel))
        .layer(CorsLayer::permissive())
        .with_state(state)
}

async fn guard_admin_inner(state: &BridgeState, headers: &HeaderMap) -> bool {
    let provided = headers.get("x-admin-key").and_then(|value| value.to_str().ok()).unwrap_or("");
    !state.admin_key.is_empty() && provided == state.admin_key
}

async fn oauth_cancel(State(state): State<BridgeState>, headers: HeaderMap) -> Response {
    if !guard_admin_inner(&state, &headers).await {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "admin key is missing or invalid"}))).into_response();
    }
    let _ = std::fs::remove_file("auths/login-state.json");
    ly("The pending OAuth login was cancelled from the admin panel");
    Json(json!({"cancelled": true})).into_response()
}

async fn oauth_accounts(State(state): State<BridgeState>, headers: HeaderMap) -> Response {
    if !guard_admin_inner(&state, &headers).await {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "admin key is missing or invalid"}))).into_response();
    }
    let accounts: Vec<serde_json::Value> = state
        .accounts
        .iter()
        .map(|account| {
            json!({
                "name": account.masked(),
                "source": if account.auth_file.is_some() { "oauth" } else { "cookie" },
                "expires_in": account.expires_at - keys::now_secs() as i64,
            })
        })
        .collect();
    Json(json!({"accounts": accounts})).into_response()
}

async fn oauth_start(State(state): State<BridgeState>, headers: HeaderMap) -> Response {
    if !guard_admin_inner(&state, &headers).await {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "admin key is missing or invalid"}))).into_response();
    }
    match crate::wb::auth::start_login(&state.transport).await {
        Ok((login_state, url)) => {
            let _ = std::fs::create_dir_all("auths");
            let record = serde_json::json!({"state": login_state});
            let _ = std::fs::write("auths/login-state.json", record.to_string());
            ly("The admin panel opened a new OAuth login link");
            Json(json!({"link": url})).into_response()
        }
        Err(err) => (StatusCode::BAD_GATEWAY, Json(json!({"error": err.to_string()}))).into_response(),
    }
}

async fn oauth_poll(State(state): State<BridgeState>, headers: HeaderMap) -> Response {
    if !guard_admin_inner(&state, &headers).await {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "admin key is missing or invalid"}))).into_response();
    }
    let login_state = match std::fs::read_to_string("auths/login-state.json") {
        Ok(text) => {
            let value: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
            value.get("state").and_then(|item| item.as_str()).unwrap_or("").to_string()
        }
        Err(_) => String::new(),
    };
    if login_state.is_empty() {
        return Json(json!({"saved": false, "pending": false})).into_response();
    }
    match crate::wb::auth::poll_login(&state.transport, &login_state).await {
        Ok(auth) => match crate::wb::auth::save(&auth) {
            Ok(path) => {
                let _ = std::fs::remove_file("auths/login-state.json");
                lg(&format!("The account {} was saved at {} from the admin panel", auth.nickname, path));
                Json(json!({"saved": true, "nickname": auth.nickname})).into_response()
            }
            Err(err) => (StatusCode::BAD_GATEWAY, Json(json!({"error": err.to_string()}))).into_response(),
        },
        Err(_) => Json(json!({"saved": false, "pending": true})).into_response(),
    }
}

async fn root() -> Response {
    (
        StatusCode::OK,
        [("content-type", "application/json")],
        Json(json!({"name": "workbuddybridge", "api": "openai-compatible"})),
    )
        .into_response()
}

async fn model_list(state: &BridgeState) -> Vec<models::Model> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let cache = state.model_cache.lock().await;
    if let Some((cached_at, models)) = cache.as_ref() {
        if now - cached_at < 300 {
            return models.clone();
        }
    }
    drop(cache);

    let account = &state.accounts[0];
    let mut headers: Vec<(String, String)> = vec![
        ("x-user-id".to_string(), account.uid.clone()),
        ("x-request-id".to_string(), uuid_v4()),
    ];
    if !account.cookie.is_empty() {
        headers.push(("cookie".to_string(), account.cookie.clone()));
    }
    if !account.access_token.is_empty() {
        headers.push(("authorization".to_string(), format!("Bearer {}", account.access_token)));
    }
    let header_refs: Vec<(&str, String)> = headers
        .iter()
        .map(|(name, value)| (name.as_str(), value.clone()))
        .collect();
    let response = state
        .transport
        .request(
            "GET",
            "https://www.workbuddy.ai/console/enterprises/personal/models",
            &header_refs,
            None,
            60,
        )
        .await;
    let parsed = match response {
        Ok(response) if response.status == 200 => models::parse_models(&response.body),
        _ => Vec::new(),
    };
    let parsed = if parsed.is_empty() {
        fallback_models()
    } else {
        parsed
    };
    if parsed.is_empty() {
        return Vec::new();
    }
    let mut cache = state.model_cache.lock().await;
    *cache = Some((now, parsed.clone()));
    parsed
}

async fn list_models(State(state): State<BridgeState>) -> Response {
    let list = model_list(&state).await;
    let data: Vec<serde_json::Value> = list
        .iter()
        .map(|model| {
            json!({
                "id": model.id,
                "object": "model",
                "owned_by": "workbuddy",
                "name": model.name,
                "credits": model.credits,
                "supports_tool_call": model.supports_tool_call,
                "supports_images": model.supports_images,
                "max_input_tokens": model.max_input_tokens
            })
        })
        .collect();
    Json(json!({"object": "list", "data": data})).into_response()
}

fn fallback_models() -> Vec<models::Model> {
    vec![
        models::Model {
            id: String::from("deepseek-v4.1-flash"),
            name: String::from("DeepSeek V4.1 Flash"),
            credits: String::new(),
            supports_tool_call: true,
            supports_images: false,
            max_input_tokens: 128000,
        },
        models::Model {
            id: String::from("deepseek-v4.1-flash-sg"),
            name: String::from("DeepSeek V4.1 Flash SG"),
            credits: String::new(),
            supports_tool_call: true,
            supports_images: false,
            max_input_tokens: 128000,
        },
        models::Model {
            id: String::from("hy4flash-free"),
            name: String::from("Hy4 Flash"),
            credits: String::new(),
            supports_tool_call: false,
            supports_images: false,
            max_input_tokens: 64000,
        },
    ]
}

async fn auth_key(headers: &HeaderMap) -> Option<String> {
    headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(|value| value.trim().to_string())
}

#[allow(clippy::result_large_err)]
async fn check_quota(state: &BridgeState, secret: &str) -> Result<(), Response> {
    let Some(mut key) = state.ledger.find(secret).await else {
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(json!({"error": {"message": "api key is not valid"}})),
        )
            .into_response());
    };
    if key.status != "active" {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({"error": {"message": "api key has been revoked"}})),
        )
            .into_response());
    }

    let now = keys::now_secs();
    let due = match key.quota.reset.as_str() {
        "daily" => now.saturating_sub(86_400) >= key.quota.last_reset,
        "weekly" => now.saturating_sub(604_800) >= key.quota.last_reset,
        "monthly" => now.saturating_sub(2_592_000) >= key.quota.last_reset,
        _ => false,
    };
    if due {
        key.quota.used_tokens = 0;
        key.quota.used_requests = 0;
        key.quota.last_reset = now;
        let mut store = state.ledger.store.lock().await;
        if let Some(stored) = store.keys.iter_mut().find(|item| item.id == key.id) {
            stored.quota.used_tokens = 0;
            stored.quota.used_requests = 0;
            stored.quota.last_reset = now;
        }
        drop(store);
        let _ = state.ledger.save().await;
    }

    if key.quota.requests > 0 && key.quota.used_requests >= key.quota.requests {
        return Err((
            StatusCode::PAYMENT_REQUIRED,
            Json(json!({"error": {
                "message": "request quota exhausted, waiting for admin reset",
                "code": "insufficient_quota"
            }})),
        )
            .into_response());
    }

    if key.rpm > 0 {
        let mut store = state.ledger.store.lock().await;
        let stamps = store.stamps.entry(key.id.clone()).or_default();
        let cutoff = now.saturating_sub(60);
        stamps.window.retain(|stamp| *stamp >= cutoff);
        if stamps.window.len() as u64 >= key.rpm {
            return Err((
                StatusCode::TOO_MANY_REQUESTS,
                Json(json!({"error": {
                    "message": "rate limit exceeded, retry later",
                    "code": "rate_limit_exceeded"
                }})),
            )
                .into_response());
        }
        stamps.window.push(now);
        drop(store);
    }

    Ok(())
}

async fn debit_tokens(state: &BridgeState, secret: &str, tokens: u64, requests: u64) {
    let mut store = state.ledger.store.lock().await;
    if let Some(key) = store.keys.iter_mut().find(|item| item.secret == secret) {
        key.quota.used_tokens = key.quota.used_tokens.saturating_add(tokens);
        key.quota.used_requests = key.quota.used_requests.saturating_add(requests);
    }
    drop(store);
    let _ = state.ledger.save().await;
}

async fn chat_completions(
    State(state): State<BridgeState>,
    headers: HeaderMap,
    Json(request): Json<ChatRequest>,
) -> Response {
    let secret = match auth_key(&headers).await {
        Some(secret) => secret,
        None => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({"error": {"message": "missing bearer api key"}})),
            )
                .into_response()
        }
    };

    if let Err(response) = check_quota(&state, &secret).await {
        return response;
    }

    let accounts = state.accounts.clone();
    if accounts.is_empty() {
        let _ = debit_tokens(&state, &secret, 0, 1).await;
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"error": {"message": "no cookie accounts are loaded"}})),
        )
            .into_response();
    }

    let rotation = state.rotation;
    let now_value = crate::wb::auth::now_secs();
    let mut usable: Vec<Account> = Vec::new();
    {
        let cooled = state.cooldowns.lock().await;
        for item in accounts.iter() {
            let blocked = cooled.get(&item.name).map(|until| *until >= now_value).unwrap_or(false);
            if !blocked {
                usable.push(item.clone());
            }
        }
    }
    if usable.is_empty() {
        state.cooldowns.lock().await.clear();
        usable = (*accounts).clone();
    }
    let (_account, _) = match state.rotator.pick(&usable, rotation, None) {
        Some(pick) => pick,
        None => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({"error": {"message": "no cookie accounts are available"}})),
            )
                .into_response()
        }
    };
    let _ = &accounts;

    let has_tools = request.tools.as_ref().map(|tools| tools.as_array().map(|list| !list.is_empty()).unwrap_or(false)).unwrap_or(false);
    if has_tools {
        let token_ready = usable.iter().any(|account| !account.access_token.is_empty());
        if token_ready {
            ly(&format!("The turn uses the chat api for account {}", usable[0].masked()));
            return if request.stream {
                run_api_stream(state, usable, request.clone()).await
            } else {
                run_api_plain(state, usable, request.clone()).await
            };
        }
        ly("The chat api path was skipped because the account holds no token");
    }

    let mut prompt = openai::build_prompt(&request.messages);
    if let Some(tools) = request.tools.clone() {
        prompt.push_str("\n\n");
        prompt.push_str(&openai::tools_block(&tools));
    }
    let blocks = openai::build_blocks(&request.messages);
    if prompt.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": {"message": "messages do not contain any usable text"}})),
        )
            .into_response();
    }

    if request.stream {
        run_stream(state, usable, prompt, blocks, request.model, secret).await
    } else {
        run_plain(state, usable, prompt, blocks, request.model, secret).await
    }
}

fn messages_as_values(messages: &[openai::ChatMessage]) -> Vec<serde_json::Value> {
    messages
        .iter()
        .map(|message| {
            let mut item = json!({
                "role": message.role,
                "content": message.content,
            });
            if let Some(calls) = &message.tool_calls {
                item["tool_calls"] = calls.clone();
            }
            if let Some(name) = &message.name {
                item["name"] = json!(name);
            }
            item
        })
        .collect()
}

async fn run_api_turn(
    state: &BridgeState,
    account: &Account,
    request: &openai::ChatRequest,
    live: Option<UnboundedSender<Result<Event, std::convert::Infallible>>>,
    turn_id: &str,
    turn_created: u64,
) -> Result<String, AppError> {
    let turn_transport = state.transport.with_proxy(proxy_for(state, account));
    let mut access_token = account.access_token.clone();
    let mut refresh_token = account.refresh_token.clone();
    let mut expires_at = account.expires_at;
    let mut domain = account.domain.clone();
    {
        let runtime = state.auth_runtime.lock().await;
        if let Some(saved) = runtime.get(&account.name) {
            access_token = saved.access_token.clone();
            refresh_token = saved.refresh_token.clone();
            expires_at = saved.expires_at;
            domain = saved.domain.clone();
        }
    }
    if !refresh_token.is_empty() && crate::wb::auth::needs_refresh(&crate::wb::auth::AuthFile {
        access_token: access_token.clone(),
        refresh_token: refresh_token.clone(),
        expires_at,
        domain: domain.clone(),
        ..Default::default()
    }) {
        let mut candidate = crate::wb::auth::AuthFile {
            access_token: access_token.clone(),
            refresh_token: refresh_token.clone(),
            expires_at,
            domain,
            ..Default::default()
        };
        match crate::wb::auth::refresh(&turn_transport, &mut candidate).await {
            Ok(()) => {
                if let Some(path) = &account.auth_file {
                    let _ = std::fs::write(path, serde_json::to_string_pretty(&candidate).unwrap_or_default());
                }
                state.auth_runtime.lock().await.insert(account.name.clone(), candidate.clone());
                access_token = candidate.access_token;
            }
            Err(_) => {}
        }
    }

    let values = messages_as_values(&request.messages);
    let body = chat::build_body(
        &request.model,
        true,
        &chat::normalize_messages(&values),
        request.tools.as_ref(),
        request.tool_choice.as_ref(),
        request.temperature.as_ref(),
        request.max_tokens.as_ref(),
    );
    let body = match crate::wb::auth::jwt_uid(&access_token) {
        Some(_) => body,
        None => body,
    };
    let (status, mut events) = chat::connect(&turn_transport, &access_token, &account.uid, &body.to_string()).await?;
    if let Some(err) = chat::status_error(status) {
        let mut note = String::new();
        let mut code = String::new();
        for _ in 0..40 {
            match tokio::time::timeout(Duration::from_millis(800), events.recv()).await {
                Ok(Some(line)) => note.push_str(&line),
                _ => break,
            }
            if note.len() > 4000 {
                break;
            }
        }
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(note.trim()) {
            code = crate::wb::auth::find_string(&value, "code").unwrap_or_default();
            note = crate::wb::auth::find_string(&value, "message").unwrap_or(note);
        }
        let cleaned = openai::clean_note(&note);
        lr(&format!(
            "The chat api refused the turn with status {} on account {}",
            status,
            account.masked()
        ));
        if !code.is_empty() {
            lr(&format!("The chat api gave the code {}", code));
        }
        if !cleaned.is_empty() {
            lr(&format!("The chat api gave the note {}", cleaned));
        }
        return Err(err);
    }
    ly(&format!("The chat api accepted the turn on account {}", account.masked()));

    let mut text_out = String::new();
    let mut finish = String::new();
    loop {
        let next = tokio::time::timeout(Duration::from_secs(600), events.recv()).await;
        let line = match next {
            Ok(Some(line)) => line,
            Ok(None) => break,
            Err(_) => {
                ly("The chat api stream hit the ten minute turn limit and was stopped");
                break;
            }
        };
        let line = line.trim().to_string();
        if line.is_empty() {
            continue;
        }
        let chunk = match chat::parse_chunk(&line) {
            Some(chunk) => chunk,
            None => continue,
        };
        if chunk.done {
            break;
        }
        if let Some(reason) = &chunk.finish {
            finish = reason.clone();
        }
        if !chunk.reasoning.is_empty() {
            if let Some(tx) = live.as_ref() {
                let _ = tx.unbounded_send(Ok(frame_event(turn_id, turn_created, &request.model, json!({"reasoning_content": chunk.reasoning, "reasoning": chunk.reasoning}), None)));
            }
        }
        if !chunk.content.is_empty() {
            text_out.push_str(&chunk.content);
            if let Some(tx) = live.as_ref() {
                let _ = tx.unbounded_send(Ok(frame_event(turn_id, turn_created, &request.model, json!({"content": chunk.content}), None)));
            }
        }
        if let Some(calls) = &chunk.tool_calls {
            if let Some(tx) = live.as_ref() {
                let _ = tx.unbounded_send(Ok(frame_event(turn_id, turn_created, &request.model, json!({"tool_calls": calls}), None)));
            }
        }

    }
    if finish.is_empty() {
        finish = String::from("stop");
    }
    if let Some(tx) = live.as_ref() {
        let calls = openai::detect_tool_calls(&text_out);
        let reason = if calls.is_some() { "tool_calls" } else { finish.as_str() };
        if let Some(calls) = calls {
            let _ = tx.unbounded_send(Ok(frame_event(turn_id, turn_created, &request.model, json!({"tool_calls": calls}), None)));
        }
        let _ = tx.unbounded_send(Ok(frame_event(turn_id, turn_created, &request.model, json!({}), Some(reason))));
        let _ = tx.unbounded_send(Ok(Event::default().event("done").data("[DONE]")));
    }
    Ok(text_out)
}

async fn run_api_plain(
    state: BridgeState,
    candidates: Vec<Account>,
    request: openai::ChatRequest,
) -> Response {
    let turn_id = format!("chatcmpl-{}", conv::uuid_v4());
    let turn_created = keys::now_secs();
    let mut last_err = None;
    for account in candidates.iter() {
        match run_api_turn(&state, account, &request, None, &turn_id, turn_created).await {
            Ok(text) => {
                let message = if let Some(calls) = openai::detect_tool_calls(&text) {
                    json!({
                        "role": "assistant",
                        "content": null,
                        "tool_calls": calls
                    })
                } else {
                    json!({"role": "assistant", "content": text})
                };
                let reason = if message.get("tool_calls").is_some() { "tool_calls" } else { "stop" };
                return Json(json!({
                    "id": turn_id,
                    "object": "chat.completion",
                    "created": turn_created,
                    "model": request.model,
                    "choices": [{
                        "index": 0,
                        "message": message,
                        "finish_reason": reason
                    }],
                    "usage": {"prompt_tokens": 0, "completion_tokens": 0, "total_tokens": 0}
                })).into_response();
            }
            Err(err) => {
                mark_cooldown(&state, account, &err).await;
                if retryable(&err) {
                    ly("The request moves to the next account after a refused turn");
                    last_err = Some(err);
                    continue;
                }
                return error_response(&err);
            }
        }
    }
    match last_err {
        Some(err) => error_response(&err),
        None => error_response(&AppError::upstream(String::from(
            "no cookie account could serve this request",
        ))),
    }
}

async fn run_api_stream(
    state: BridgeState,
    candidates: Vec<Account>,
    request: openai::ChatRequest,
) -> Response {
    let turn_id = format!("chatcmpl-{}", conv::uuid_v4());
    let turn_created = keys::now_secs();
    let (tx, rx) = futures::channel::mpsc::unbounded::<Result<Event, std::convert::Infallible>>();
    tokio::spawn(async move {
        let mut last_err = None;
        for account in candidates.iter() {
            match run_api_turn(&state, account, &request, Some(tx.clone()), &turn_id, turn_created).await {
                Ok(_) => {
                    last_err = None;
                    break;
                }
                Err(err) => {
                    mark_cooldown(&state, account, &err).await;
                    if retryable(&err) {
                        ly("The stream moves to the next account after a refused turn");
                        last_err = Some(err);
                        continue;
                    }
                    last_err = Some(err);
                    break;
                }
            }
        }
        if let Some(err) = last_err {
            lr(&format!("The chat api turn failed with reason {}", err));
            let _ = tx.unbounded_send(Ok(Event::default().event("error").data(json!({"error": {"message": err.to_string()}}).to_string())));
            let _ = tx.unbounded_send(Ok(Event::default().event("done").data("[DONE]")));
        }
    });
    Sse::new(rx)
        .keep_alive(KeepAlive::default())
        .into_response()
}

async fn run_plain(
    state: BridgeState,
    candidates: Vec<Account>,
    prompt: String,
    blocks: Vec<serde_json::Value>,
    model: String,
    secret: String,
) -> Response {
    let mut last_err = None;
    for account in candidates.iter() {
    match execute_turn(&state, account, &prompt, blocks.clone(), &model, &secret, None).await {
        Ok((text, thought, _tools)) => {
            let message = if let Some(calls) = openai::detect_tool_calls(&text) {
                json!({
                    "role": "assistant",
                    "content": null,
                    "reasoning_content": thought,
                    "tool_calls": calls
                })
            } else {
                json!({
                    "role": "assistant",
                    "content": text,
                    "reasoning_content": thought,
                    "reasoning": thought
                })
            };
            let finish = if message.get("tool_calls").is_some() { "tool_calls" } else { "stop" };
            return Json(json!({
                "id": format!("chatcmpl-{}", conv::uuid_v4()),
                "object": "chat.completion",
                "created": keys::now_secs(),
                "model": model,
                "choices": [{
                    "index": 0,
                    "message": message,
                    "finish_reason": finish
                }],
                "usage": {"prompt_tokens": 0, "completion_tokens": 0, "total_tokens": 0}
            }))
            .into_response()
            }
            Err(err) => {
                mark_cooldown(&state, account, &err).await;
                if retryable(&err) {
                    ly("The request moves to the next account after a refused turn");
                    last_err = Some(err);
                    continue;
                }
                return error_response(&err);
            }
        }
    }
    match last_err {
        Some(err) => error_response(&err),
        None => error_response(&AppError::upstream(String::from(
            "no cookie account could serve this request",
        ))),
    }
}

fn proxy_for(state: &BridgeState, account: &Account) -> Option<String> {
    if state.proxy_pool.is_empty() {
        return None;
    }
    if state.round_robin_proxy {
        let index = state.proxy_counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        return Some(state.proxy_pool[index % state.proxy_pool.len()].clone());
    }
    let index = state
        .accounts
        .iter()
        .position(|item| item.name == account.name)
        .unwrap_or(0);
    Some(state.proxy_pool[index % state.proxy_pool.len()].clone())
}

fn retryable(err: &AppError) -> bool {
    let text = err.to_string();
    text.contains("429") || text.contains("401") || text.contains("403") || text.contains("frequency")
}

async fn mark_cooldown(state: &BridgeState, account: &Account, err: &AppError) {
    if !retryable(err) {
        return;
    }
    let until = crate::wb::auth::now_secs() + 300;
    state.cooldowns.lock().await.insert(account.name.clone(), until);
    ly(&format!("Account {} was put on a short cooldown after a refused request", account.masked()));
}

pub struct ThinkTag {
    decided: bool,
    active: bool,
    inside: bool,
    pending: String,
}

impl ThinkTag {
    pub fn new() -> ThinkTag {
        ThinkTag {
            decided: false,
            active: false,
            inside: false,
            pending: String::new(),
        }
    }

    pub fn feed(&mut self, text: &str) -> (String, String) {
        self.pending.push_str(text);
        let open = "<think:";
        let close = "</think:";
        if !self.decided {
            if self.pending.len() < open.len() && open.starts_with(&self.pending) {
                return (String::new(), String::new());
            }
            self.decided = true;
            self.active = self.pending.starts_with(open);
        }
        if !self.active {
            let out = std::mem::take(&mut self.pending);
            return (String::new(), out);
        }
        let mut think = String::new();
        let mut body = String::new();
        loop {
            if self.inside {
                match self.pending.find(close) {
                    Some(pos) => {
                        think.push_str(&self.pending[..pos]);
                        self.pending.drain(..pos + close.len());
                        self.inside = false;
                    }
                    None => {
                        think.push_str(&self.pending);
                        self.pending.clear();
                        break;
                    }
                }
            } else {
                match self.pending.find(open) {
                    Some(pos) => {
                        body.push_str(&self.pending[..pos]);
                        self.pending.drain(..pos + open.len());
                        self.inside = true;
                    }
                    None => {
                        body.push_str(&self.pending);
                        self.pending.clear();
                        break;
                    }
                }
            }
        }
        (think, body)
    }
}

fn frame_event(id: &str, created: u64, model: &str, delta: serde_json::Value, finish: Option<&str>) -> Event {
    Event::default()
        .event("chat.completion.chunk")
        .data(
            json!({
                "id": id,
                "object": "chat.completion.chunk",
                "created": created,
                "model": model,
                "choices": [{"index": 0, "delta": delta, "finish_reason": finish}]
            })
            .to_string(),
        )
}

async fn run_stream(
    state: BridgeState,
    candidates: Vec<Account>,
    prompt: String,
    blocks: Vec<serde_json::Value>,
    model: String,
    secret: String,
) -> Response {
    let id = format!("chatcmpl-{}", conv::uuid_v4());
    let created = keys::now_secs();

    let (tx, rx) = futures::channel::mpsc::unbounded::<Result<Event, std::convert::Infallible>>();
    tokio::spawn(async move {
        let mut last_err = None;
        for account in candidates.iter() {
            match execute_turn(&state, account, &prompt, blocks.clone(), &model, &secret, Some((tx.clone(), id.clone(), created))).await {
                Ok(_) => {
                    last_err = None;
                    break;
                }
                Err(err) => {
                    mark_cooldown(&state, account, &err).await;
                    if retryable(&err) {
                        ly("The stream moves to the next account after a refused turn");
                        last_err = Some(err);
                        continue;
                    }
                    last_err = Some(err);
                    break;
                }
            }
        }
        if let Some(err) = last_err {
            lr(&format!("The chat api turn failed with reason {}", err));
            let _ = tx.unbounded_send(Ok(Event::default().event("error").data(json!({"error": {"message": err.to_string()}}).to_string())));
            let _ = tx.unbounded_send(Ok(Event::default().event("done").data("[DONE]")));
        }
    });

    Sse::new(rx)
        .keep_alive(KeepAlive::default())
        .into_response()
}

async fn execute_turn(
    state: &BridgeState,
    account: &Account,
    prompt: &str,
    blocks: Vec<serde_json::Value>,
    model: &str,
    secret: &str,
    live: Option<(UnboundedSender<Result<Event, std::convert::Infallible>>, String, u64)>,
) -> Result<(String, String, Vec<String>), AppError> {
    let _gate = state.turn_gate.clone().lock_owned().await;
    let turn_transport = state.transport.with_proxy(proxy_for(state, account));

    let mut access_token = account.access_token.clone();
    let mut refresh_token = account.refresh_token.clone();
    let mut expires_at = account.expires_at;
    let mut domain = account.domain.clone();
    {
        let runtime = state.auth_runtime.lock().await;
        if let Some(saved) = runtime.get(&account.name) {
            access_token = saved.access_token.clone();
            refresh_token = saved.refresh_token.clone();
            expires_at = saved.expires_at;
            domain = saved.domain.clone();
        }
    }
    if !refresh_token.is_empty() && crate::wb::auth::needs_refresh(&crate::wb::auth::AuthFile {
        access_token: access_token.clone(),
        refresh_token: refresh_token.clone(),
        expires_at,
        domain: domain.clone(),
        ..Default::default()
    }) {
        let mut candidate = crate::wb::auth::AuthFile {
            access_token,
            refresh_token,
            expires_at,
            domain,
            ..Default::default()
        };
        match crate::wb::auth::refresh(&turn_transport, &mut candidate).await {
            Ok(()) => {
                if let Some(path) = &account.auth_file {
                    let _ = std::fs::write(path, serde_json::to_string_pretty(&candidate).unwrap_or_default());
                }
                state.auth_runtime.lock().await.insert(account.name.clone(), candidate.clone());
                access_token = candidate.access_token;
                ly(&format!("The access token for {} was refreshed automatically", account.masked()));
            }
            Err(err) => {
                lr(&format!("The token refresh for {} failed and the account needs a new login", account.masked()));
                return Err(err);
            }
        }
    }

    ly(&format!(
        "Turn started on account {} with model {}",
        account.masked(),
        model
    ));

    let mut reused = false;
    let conversation = if state.session_reuse {
        let mut store = state.sessions.lock().await;
        match store.get(secret) {
            Some(saved) => {
                reused = true;
                saved.clone()
            }
            None => {
                let fresh = conv::create(&turn_transport, &account.cookie, &access_token, &account.uid, "hi", model).await?;
                store.insert(secret.to_string(), fresh.clone());
                fresh
            }
        }
    } else {
        conv::create(&turn_transport, &account.cookie, &access_token, &account.uid, "hi", model).await?
    };
    if reused {
        ly(&format!("Conversation {} was reused on {}", conversation.session.session_id, account.masked()));
    } else {
        ly(&format!("Conversation {} was created on {}", conversation.session.session_id, account.masked()));
    }

    let (acp, mut events) = acp::connect(
        &turn_transport,
        &conversation.session.link,
        &conversation.session.token,
        &conversation.session.session_id,
    )
    .await?;
    ly(&format!("Acp stream for {} is open", account.masked()));

    acp.handshake(model).await?;
    ly(&format!("Acp handshake for {} is complete", account.masked()));
    acp.prompt(prompt, blocks, model).await?;
    ly(&format!("Prompt was sent for {}", account.masked()));
    let mut text_out = String::new();
    let mut thought_out = String::new();
    let mut tools: Vec<String> = Vec::new();
    let mut buffer = String::new();
    let mut tool_name = String::new();
    let mut in_tool = false;
    let mut think_filter = ThinkTag::new();

    let _ = (async {
        let mut chunks = 0usize;
        let mut seen_kinds = std::collections::HashSet::new();
        let started_at = std::time::Instant::now();
        loop {
            let next = tokio::time::timeout(Duration::from_secs(3), events.recv()).await;
            let chunk = match next {
                Ok(Some(chunk)) => chunk,
                Ok(None) => {
                    ly("The acp stream was closed by the upstream and the turn was finalized");
                    break;
                }
                Err(_) => {
                    if started_at.elapsed() > Duration::from_secs(600) {
                        ly("The acp stream hit the ten minute turn limit and was stopped");
                        break;
                    }
                    match conv::status(
                        &turn_transport,
                        &account.cookie,
                        &access_token,
                        &account.uid,
                        &conversation.session.session_id,
                    ).await {
                        Ok(state_text) => {
                            let lowered = state_text.to_lowercase();
                            if lowered == "completed" {
                                ly("The conversation status reached completed and the turn was finalized");
                                break;
                            }
                            if lowered == "failed" || lowered == "error" || lowered == "deleted" {
                                ly(&format!("The conversation status reached {} and the turn was closed", state_text));
                                break;
                            }
                        }
                        Err(_) => {}
                    }
                    continue;
                }
            };
            chunks += 1;
            if chunks <= 3 || chunks % 100 == 0 {
                ly(&format!("Stream chunk {} arrived ({} bytes)", chunks, chunk.len()));
            }
            buffer.push_str(&chunk);
            while let Some(pos) = buffer.find("\n\n") {
                let block = buffer[..pos].to_string();
                buffer.drain(..pos + 2);
                let mut data = String::new();
                for line in block.lines() {
                    if let Some(rest) = line.strip_prefix("data:") {
                        data.push_str(rest.trim());
                    }
                }
                if data.is_empty() {
                    continue;
                }
                let value: serde_json::Value = match serde_json::from_str(&data) {
                    Ok(value) => value,
                    Err(_) => continue,
                };
                let update = value
                    .get("params")
                    .and_then(|params| params.get("update"))
                    .cloned()
                    .unwrap_or(serde_json::Value::Null);
                let kind = update
                    .get("sessionUpdate")
                    .and_then(|kind| kind.as_str())
                    .unwrap_or("");
                if !kind.is_empty() && seen_kinds.insert(kind.to_string()) {
                    ly(&format!("A new acp update kind was seen {}", kind));
                }
                let stop_reason = update.get("stopReason").and_then(|stop| stop.as_str());
                if stop_reason.is_some() {
                    ly(&format!("The turn ended with stop reason {}", stop_reason.unwrap_or("unknown")));
                    in_tool = false;
                    break;
                }
                let kind_matched = true;
                match kind {
                    "agent_thought_chunk" | "agent_thought" | "agent_message_chunk" => {
                        let thought = kind != "agent_message_chunk";
                        let _ = kind_matched;
                        let is_thinking = update.get("content").and_then(|content| content.get("type")).and_then(|t| t.as_str()) == Some("thinking")
                            || update.get("thought").and_then(|t| t.as_bool()) == Some(true);
                        if let Some(text) = update
                            .get("content")
                            .and_then(|content| content.get("text"))
                            .and_then(|text| text.as_str())
                        {
                            if thought || is_thinking {
                                if let Some((tx, id, created)) = live.as_ref() {
                                    let _ = tx.unbounded_send(Ok(frame_event(id, *created, model, json!({"reasoning_content": text, "reasoning": text}), None)));
                                }
                                thought_out.push_str(text);
                            } else {
                                let (leaked_think, body) = think_filter.feed(text);
                                if !leaked_think.is_empty() {
                                    if let Some((tx, id, created)) = live.as_ref() {
                                        let _ = tx.unbounded_send(Ok(frame_event(id, *created, model, json!({"reasoning_content": leaked_think, "reasoning": leaked_think}), None)));
                                    }
                                    thought_out.push_str(&leaked_think);
                                }
                                if !body.is_empty() {
                                    if let Some((tx, id, created)) = live.as_ref() {
                                        let _ = tx.unbounded_send(Ok(frame_event(id, *created, model, json!({"content": body}), None)));
                                    }
                                    text_out.push_str(&body);
                                }
                            }
                        }
                    }
                    "tool_call" => {
                        tool_name = update
                            .get("title")
                            .and_then(|title| title.as_str())
                            .unwrap_or("tool")
                            .to_string();
                        in_tool = true;
                        if !tools.contains(&tool_name) {
                            tools.push(tool_name.clone());
                        }
                    }
                    "tool_call_update" => {
                        let _ = in_tool;
                    }
                    "session/endTurn" | "session_end_turn" | "session/end_turn" => {
                        in_tool = false;
                        break;
                    }
                    _ => {}
                }
            }
        }
    }).await;

    if state.delete_session && !state.session_reuse {
        acp.destroy().await;
        let _ = conv::delete(
            &turn_transport,
            &account.cookie,
            &access_token,
            &account.uid,
            &conversation.session.session_id,
        )
        .await;
        lg(&format!(
            "Session for account {} was cleaned up",
            account.masked()
        ));
    } else {
        lg(&format!(
            "Session for account {} was kept alive",
            account.masked()
        ));
    }

    if !thought_out.is_empty() {
        ly(&format!(
            "Reasoning was collected with {} characters for {}",
            thought_out.chars().count(),
            account.masked()
        ));
    }
    let tokens = text_out.split_whitespace().count() as u64;
    let _ = debit_tokens(state, secret, tokens, 1).await;
    lg(&format!(
        "Turn on account {} returned {} words",
        account.masked(),
        tokens
    ));
    if let Some((tx, id, created)) = live.as_ref() {
        let finish_reason = if openai::detect_tool_calls(&text_out).is_some() { "tool_calls" } else { "stop" };
        if let Some(calls) = openai::detect_tool_calls(&text_out) {
            let _ = tx.unbounded_send(Ok(frame_event(id, *created, model, json!({"tool_calls": calls}), None)));
        }
        let _ = tx.unbounded_send(Ok(frame_event(id, *created, model, json!({}), Some(finish_reason))));
        let _ = tx.unbounded_send(Ok(Event::default().event("done").data("[DONE]")));
    }
    Ok((text_out, thought_out, tools))
}

fn error_response(err: &AppError) -> Response {
    lr(&err.to_string());
    (
        StatusCode::BAD_GATEWAY,
        Json(json!({"error": {"message": err.to_string()}})),
    )
        .into_response()
}

pub fn build_app(state: BridgeState) -> Router {
    router(state)
}
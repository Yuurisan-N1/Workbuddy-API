use axum::extract::{Path as AxumPath, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;

use crate::admin::keys::{self, Key, Ledger, Quota};

#[derive(Clone)]
pub struct AdminState {
    pub ledger: Ledger,
    pub admin_key: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateKey {
    pub name: String,
    #[serde(default)]
    pub tokens: String,
    #[serde(default)]
    pub requests: String,
    #[serde(default)]
    pub rpm: u64,
    #[serde(default)]
    pub reset: String,
    #[serde(default)]
    pub reset_time: String,
}

#[derive(Debug, Deserialize)]
pub struct TopupBody {
    pub tokens: String,
}

#[derive(Debug, Deserialize)]
pub struct StatusBody {
    pub status: String,
}

pub fn router(state: AdminState) -> Router {
    Router::new()
        .route("/admin/keys", get(list_keys).post(create_key))
        .route(
            "/admin/keys/{id}",
            delete(delete_key).put(update_key),
        )
        .route("/admin/keys/{id}/topup", post(topup_key))
        .route("/admin/keys/{id}/reset", post(reset_key))
        .with_state(state)
}

#[allow(clippy::result_large_err)]
async fn guard(state: &AdminState, headers: &axum::http::HeaderMap) -> Result<(), Response> {
    let provided = headers
        .get("x-admin-key")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    if provided.is_empty() || state.admin_key.is_empty() || provided != state.admin_key {
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(json!({"error": {"message": "admin key is missing or invalid"}})),
        )
            .into_response());
    }
    Ok(())
}

async fn list_keys(
    State(state): State<AdminState>,
    headers: axum::http::HeaderMap,
) -> Response {
    if let Err(response) = guard(&state, &headers).await {
        return response;
    }
    let store = state.ledger.store.lock().await;
    let view: Vec<serde_json::Value> = store
        .keys
        .iter()
        .map(|key| {
            json!({
                "id": key.id,
                "name": key.name,
                "status": key.status,
                "rpm": key.rpm,
                "secret_masked": keys::mask(&key.secret),
                "quota": {
                    "tokens": key.quota.tokens,
                    "requests": key.quota.requests,
                    "used_tokens": key.quota.used_tokens,
                    "used_requests": key.quota.used_requests,
                    "reset": key.quota.reset,
                    "reset_time": key.quota.reset_time,
                    "last_reset": key.quota.last_reset
                },
                "created": key.created
            })
        })
        .collect();
    drop(store);
    Json(json!({"keys": view})).into_response()
}

async fn create_key(
    State(state): State<AdminState>,
    headers: axum::http::HeaderMap,
    Json(body): Json<CreateKey>,
) -> Response {
    if let Err(response) = guard(&state, &headers).await {
        return response;
    }
    let tokens = match keys::parse_tokens(&body.tokens) {
        Ok(value) => value,
        Err(err) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": {"message": err.to_string()}})),
            )
                .into_response()
        }
    };
    let requests = match keys::parse_count(&body.requests) {
        Ok(value) => value,
        Err(err) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": {"message": err.to_string()}})),
            )
                .into_response()
        }
    };
    let id = keys::new_secret().replace("wb_", "id_");
    let secret = keys::new_secret();
    let now = keys::now_secs();
    let key = Key {
        id,
        secret,
        name: body.name,
        status: String::from("active"),
        rpm: body.rpm,
        quota: Quota {
            tokens,
            requests,
            used_tokens: 0,
            used_requests: 0,
            reset: if body.reset.is_empty() {
                String::from("none")
            } else {
                body.reset
            },
            reset_time: if body.reset_time.is_empty() {
                String::from("03:00")
            } else {
                body.reset_time
            },
            last_reset: now,
        },
        created: now,
    };
    let secret_clone = key.secret.clone();
    let masked = keys::mask(&secret_clone);
    if let Err(err) = state.ledger.add(key).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": {"message": err.to_string()}})),
        )
            .into_response();
    }
    Json(json!({"key": secret_clone, "masked": masked})).into_response()
}

async fn delete_key(
    State(state): State<AdminState>,
    headers: axum::http::HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Response {
    if let Err(response) = guard(&state, &headers).await {
        return response;
    }
    if let Err(err) = state.ledger.remove(&id).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": {"message": err.to_string()}})),
        )
            .into_response();
    }
    Json(json!({"deleted": id})).into_response()
}

async fn update_key(
    State(state): State<AdminState>,
    headers: axum::http::HeaderMap,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<StatusBody>,
) -> Response {
    if let Err(response) = guard(&state, &headers).await {
        return response;
    }
    let status = body.status;
    if status != "active" && status != "revoked" {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": {"message": "status must be active or revoked"}})),
        )
            .into_response();
    }
    if let Err(err) = state.ledger.set_status(&id, &status).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": {"message": err.to_string()}})),
        )
            .into_response();
    }
    Json(json!({"id": id, "status": status})).into_response()
}

async fn topup_key(
    State(state): State<AdminState>,
    headers: axum::http::HeaderMap,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<TopupBody>,
) -> Response {
    if let Err(response) = guard(&state, &headers).await {
        return response;
    }
    let tokens = match keys::parse_tokens(&body.tokens) {
        Ok(value) => value,
        Err(err) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": {"message": err.to_string()}})),
            )
                .into_response()
        }
    };
    if let Err(err) = state.ledger.topup(&id, tokens).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": {"message": err.to_string()}})),
        )
            .into_response();
    }
    Json(json!({"id": id, "tokens_added": tokens})).into_response()
}

async fn reset_key(
    State(state): State<AdminState>,
    headers: axum::http::HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Response {
    if let Err(response) = guard(&state, &headers).await {
        return response;
    }
    if let Err(err) = state.ledger.reset_counters(&id).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": {"message": err.to_string()}})),
        )
            .into_response();
    }
    Json(json!({"id": id, "reset": true})).into_response()
}

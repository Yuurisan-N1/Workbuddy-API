use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::Router;

pub const INDEX_HTML: &str = include_str!("../../assets/web/index.html");
pub const TOKENS_CSS: &str = include_str!("../../assets/web/css/tokens.css");
pub const GLASS_CSS: &str = include_str!("../../assets/web/css/glass.css");
pub const LAYOUT_CSS: &str = include_str!("../../assets/web/css/layout.css");
pub const MOTION_CSS: &str = include_str!("../../assets/web/css/motion.css");
pub const API_JS: &str = include_str!("../../assets/web/js/api.js");
pub const STORE_JS: &str = include_str!("../../assets/web/js/store.js");
pub const COMPONENTS_JS: &str = include_str!("../../assets/web/js/components.js");
pub const MAIN_JS: &str = include_str!("../../assets/web/js/main.js");

pub fn router() -> Router {
    Router::new()
        .route("/admin", get(admin_page))
        .route("/admin/", get(admin_page))
        .route("/admin/assets/css/tokens.css", get(css_tokens))
        .route("/admin/assets/css/glass.css", get(css_glass))
        .route("/admin/assets/css/layout.css", get(css_layout))
        .route("/admin/assets/css/motion.css", get(css_motion))
        .route("/admin/assets/js/api.js", get(js_api))
        .route("/admin/assets/js/store.js", get(js_store))
        .route("/admin/assets/js/components.js", get(js_components))
        .route("/admin/assets/js/main.js", get(js_main))
}

async fn admin_page() -> Response {
    Html(INDEX_HTML).into_response()
}

async fn css_tokens() -> Response {
    (
        StatusCode::OK,
        [("content-type", "text/css; charset=utf-8")],
        TOKENS_CSS,
    )
        .into_response()
}

async fn css_glass() -> Response {
    (
        StatusCode::OK,
        [("content-type", "text/css; charset=utf-8")],
        GLASS_CSS,
    )
        .into_response()
}

async fn css_layout() -> Response {
    (
        StatusCode::OK,
        [("content-type", "text/css; charset=utf-8")],
        LAYOUT_CSS,
    )
        .into_response()
}

async fn css_motion() -> Response {
    (
        StatusCode::OK,
        [("content-type", "text/css; charset=utf-8")],
        MOTION_CSS,
    )
        .into_response()
}

async fn js_api() -> Response {
    (
        StatusCode::OK,
        [("content-type", "application/javascript; charset=utf-8")],
        API_JS,
    )
        .into_response()
}

async fn js_store() -> Response {
    (
        StatusCode::OK,
        [("content-type", "application/javascript; charset=utf-8")],
        STORE_JS,
    )
        .into_response()
}

async fn js_components() -> Response {
    (
        StatusCode::OK,
        [("content-type", "application/javascript; charset=utf-8")],
        COMPONENTS_JS,
    )
        .into_response()
}

async fn js_main() -> Response {
    (
        StatusCode::OK,
        [("content-type", "application/javascript; charset=utf-8")],
        MAIN_JS,
    )
        .into_response()
}

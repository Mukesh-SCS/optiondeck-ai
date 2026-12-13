//! Loopback CORS + per-instance session token for mutating APIs / WebSockets.

use axum::extract::Request;
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use tower_http::cors::{AllowOrigin, CorsLayer};

use crate::state::AppState;

pub const SESSION_HEADER: &str = "x-optiondesk-session";

pub fn cors_layer(allowed: &[String]) -> CorsLayer {
    let origins: Vec<HeaderValue> = allowed
        .iter()
        .filter_map(|o| HeaderValue::from_str(o).ok())
        .collect();
    CorsLayer::new()
        .allow_origin(AllowOrigin::list(origins))
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::DELETE,
            Method::OPTIONS,
            Method::HEAD,
        ])
        .allow_headers([
            header::CONTENT_TYPE,
            header::ACCEPT,
            header::AUTHORIZATION,
            header::HeaderName::from_static(SESSION_HEADER),
        ])
        .max_age(std::time::Duration::from_secs(600))
}

pub fn extract_session_token(headers: &HeaderMap, query: Option<&str>) -> Option<String> {
    if let Some(v) = headers.get(SESSION_HEADER).and_then(|v| v.to_str().ok()) {
        let t = v.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    if let Some(auth) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        if let Some(rest) = auth.strip_prefix("Bearer ") {
            let t = rest.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    if let Some(q) = query {
        for part in q.split('&') {
            if let Some(v) = part.strip_prefix("desk_token=") {
                let t = v.trim();
                if !t.is_empty() {
                    return Some(t.to_string());
                }
            }
            if let Some(v) = part.strip_prefix("token=") {
                let t = v.trim();
                if !t.is_empty() {
                    return Some(t.to_string());
                }
            }
        }
    }
    None
}

pub fn origin_allowed(headers: &HeaderMap, allowed: &[String]) -> bool {
    let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else {
        // Non-browser / same-origin navigations may omit Origin
        return true;
    };
    allowed.iter().any(|a| a == origin)
}

pub fn host_is_loopback(headers: &HeaderMap) -> bool {
    let Some(host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let host = host.split(':').next().unwrap_or(host);
    host.eq_ignore_ascii_case("127.0.0.1")
        || host.eq_ignore_ascii_case("localhost")
        || host == "::1"
}

fn is_mutating(method: &Method) -> bool {
    !matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS)
}

fn path_requires_token(path: &str, method: &Method) -> bool {
    if path.starts_with("/ws/") {
        return true;
    }
    if is_mutating(method) {
        return true;
    }
    // Sensitive local reads: workspace prefs and credential presence.
    if path.starts_with("/api/ai/secrets/")
        || path == "/api/workspace"
        || path == "/api/diagnostics"
    {
        return true;
    }
    false
}

pub async fn session_guard(
    axum::extract::State(state): axum::extract::State<AppState>,
    req: Request,
    next: Next,
) -> Response {
    let path = req.uri().path().to_string();
    let method = req.method().clone();
    let headers = req.headers().clone();
    let query = req.uri().query().map(|s| s.to_string());

    if !host_is_loopback(&headers) {
        return (
            StatusCode::FORBIDDEN,
            "Host must be loopback (127.0.0.1/localhost)",
        )
            .into_response();
    }

    if !origin_allowed(&headers, &state.allowed_origins) {
        return (StatusCode::FORBIDDEN, "Origin not allowed").into_response();
    }

    let needs_token = state.require_session_token && path_requires_token(&path, &method);
    if needs_token {
        let provided = extract_session_token(&headers, query.as_deref());
        let ok = provided
            .as_deref()
            .is_some_and(|t| t == state.session_token.as_str());
        if !ok {
            return (
                StatusCode::UNAUTHORIZED,
                "Missing or invalid OptionDesk session token",
            )
                .into_response();
        }
    }

    next.run(req).await
}

pub fn validate_ws_upgrade(
    headers: &HeaderMap,
    query: Option<&str>,
    state: &AppState,
) -> Result<(), StatusCode> {
    if !host_is_loopback(headers) {
        return Err(StatusCode::FORBIDDEN);
    }
    if !origin_allowed(headers, &state.allowed_origins) {
        return Err(StatusCode::FORBIDDEN);
    }
    if state.require_session_token {
        let provided = extract_session_token(headers, query);
        if provided.as_deref() != Some(state.session_token.as_str()) {
            return Err(StatusCode::UNAUTHORIZED);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderMap;

    #[test]
    fn extracts_header_token() {
        let mut h = HeaderMap::new();
        h.insert(SESSION_HEADER, HeaderValue::from_static("abc"));
        assert_eq!(extract_session_token(&h, None).as_deref(), Some("abc"));
    }

    #[test]
    fn extracts_query_token() {
        let h = HeaderMap::new();
        assert_eq!(
            extract_session_token(&h, Some("desk_token=xyz&x=1")).as_deref(),
            Some("xyz")
        );
    }

    #[test]
    fn sensitive_reads_require_token() {
        assert!(path_requires_token("/api/workspace", &Method::GET));
        assert!(path_requires_token("/api/ai/secrets/gemini", &Method::GET));
        assert!(path_requires_token("/api/ai/secrets/gemini", &Method::DELETE));
        assert!(!path_requires_token("/api/health", &Method::GET));
        assert!(path_requires_token("/api/ai/analyze", &Method::POST));
    }
}

//! The loopback server's guards against web pages in the user's browser: a Host other than
//! `127.0.0.1:<port>` or `localhost:<port>` is refused (DNS rebinding), and a write must be
//! `Content-Type: application/json` (no form posts). No CORS layer exists anywhere, so no CORS header is ever sent.

use axum::extract::{Request, State};
use axum::http::{header, Method};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::Router;

use crate::error::ApiError;

/// The router behind the guards, for the loopback server listening on `port`.
pub fn guarded(router: Router, port: u16) -> Router {
    router.layer(middleware::from_fn_with_state(port, check))
}

async fn check(State(port): State<u16>, req: Request, next: Next) -> Response {
    match allowed(port, &req) {
        Ok(()) => next.run(req).await,
        Err(e) => e.into_response(),
    }
}

fn allowed(port: u16, req: &Request) -> Result<(), ApiError> {
    let host = req.headers().get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or_default();
    if host != format!("127.0.0.1:{port}") && host != format!("localhost:{port}") {
        return Err(ApiError::ForbiddenHost(port));
    }
    if !matches!(*req.method(), Method::GET | Method::HEAD) && !is_json(req) {
        return Err(ApiError::UnsupportedMediaType);
    }
    Ok(())
}

/// `application/json`, with or without parameters (`; charset=utf-8`).
fn is_json(req: &Request) -> bool {
    req.headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .is_some_and(|m| m.trim().eq_ignore_ascii_case("application/json"))
}

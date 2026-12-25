use std::sync::Arc;

use axum::Router;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode, header::AUTHORIZATION};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService,
    session::local::LocalSessionManager,
};
use tokio::io::AsyncReadExt;
use tokio_util::sync::CancellationToken;
use tower_http::cors::{AllowHeaders, AllowMethods, CorsLayer};

use crate::config::AppConfig;
use crate::server::{QuickDeskMcpServer, SharedState};
use crate::ws_client::WsClient;

/// True only for `Authorization: Bearer <expected>`; compares in constant time.
fn is_authorized(headers: &HeaderMap, expected: &str) -> bool {
    let Some(given) = headers
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .map(|(_, token)| token.as_bytes())
    else {
        return false;
    };
    let expected = expected.as_bytes();
    !expected.is_empty()
        && given.len() == expected.len()
        && given.iter().zip(expected).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0
}

async fn require_token(State(token): State<Arc<str>>, req: Request, next: Next) -> Response {
    if is_authorized(req.headers(), &token) {
        next.run(req).await
    } else {
        (StatusCode::UNAUTHORIZED, "missing or invalid bearer token").into_response()
    }
}

pub async fn start_http(
    config: &AppConfig,
    ws: WsClient,
    shared_state: Arc<SharedState>,
) -> Result<(), Box<dyn std::error::Error>> {
    let ct = CancellationToken::new();
    let allowed_devices = config.allowed_devices.clone().unwrap_or_default();
    let session_manager = Arc::new(LocalSessionManager::default());

    let mcp_service: StreamableHttpService<QuickDeskMcpServer, LocalSessionManager> =
        StreamableHttpService::new(
            move || {
                Ok(QuickDeskMcpServer::new(
                    ws.clone(),
                    allowed_devices.clone(),
                    shared_state.clone(),
                ))
            },
            session_manager,
            StreamableHttpServerConfig {
                stateful_mode: !config.stateless,
                cancellation_token: ct.child_token(),
                ..Default::default()
            },
        );

    let http_token: Arc<str> = config
        .http_token
        .as_deref()
        .filter(|t| !t.is_empty())
        .ok_or("HTTP transport requires a token")?
        .into();

    let app = Router::new()
        .nest_service("/mcp", mcp_service)
        .layer(middleware::from_fn_with_state(http_token, require_token))
        .route(
            "/health",
            axum::routing::get(|| async { "ok" }),
        );

    // Apply CORS layer when cors_origin is configured
    let app = if let Some(origins) = &config.cors_origin {
        let allowed_origins: Vec<axum::http::HeaderValue> = origins
            .iter()
            .filter_map(|o| o.parse().ok())
            .collect();

        let cors = CorsLayer::new()
            .allow_origin(allowed_origins)
            .allow_methods(AllowMethods::any())
            .allow_headers(AllowHeaders::any());

        tracing::info!("CORS enabled for origins: {:?}", origins);
        app.layer(cors)
    } else {
        app
    };

    let bind_addr = format!("{}:{}", config.host, config.port);
    let listener = tokio::net::TcpListener::bind(&bind_addr).await?;
    let local_addr = listener.local_addr()?;

    tracing::info!("MCP HTTP server listening on http://{}", local_addr);
    tracing::info!(
        "  MCP endpoint: http://{}/mcp",
        local_addr
    );
    tracing::info!(
        "  Health check: http://{}/health",
        local_addr
    );
    tracing::info!(
        "  Session mode: {}",
        if config.stateless { "stateless" } else { "stateful" }
    );

    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            let ctrl_c = tokio::signal::ctrl_c();
            let stdin_eof = async {
                // Detect parent process closing our stdin pipe.
                // On Windows, QProcess::terminate() sends WM_CLOSE which
                // console apps can't receive. Instead, the parent closes
                // our stdin before calling terminate, and we detect the EOF.
                let mut stdin = tokio::io::stdin();
                let mut buf = [0u8; 1];
                loop {
                    match stdin.read(&mut buf).await {
                        Ok(0) | Err(_) => break, // EOF or error
                        Ok(_) => continue,        // ignore stray bytes
                    }
                }
            };
            tokio::select! {
                _ = ctrl_c => {},
                _ = stdin_eof => {},
            }
            tracing::info!("Shutting down HTTP server...");
            ct.cancel();
        })
        .await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(value: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert(AUTHORIZATION, value.parse().unwrap());
        h
    }

    #[test]
    fn only_the_exact_bearer_token_is_accepted() {
        assert!(is_authorized(&headers("Bearer secret"), "secret"));
        assert!(is_authorized(&headers("bearer secret"), "secret"));
        assert!(!is_authorized(&HeaderMap::new(), "secret"));
        for bad in ["secret", "Bearer", "Bearer ", "Bearer secre", "Bearer secret2", "Basic secret"] {
            assert!(!is_authorized(&headers(bad), "secret"), "{bad}");
        }
        assert!(!is_authorized(&headers("Bearer "), ""));
    }
}

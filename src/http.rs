use std::sync::Arc;

use axum::Router;
use axum::extract::{Path, Query, Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use serde::Deserialize;

use crate::input::View;
use crate::mcp::McpServer;
use crate::rules;
use crate::service::{Answer, Service};

#[derive(Default, Deserialize)]
#[serde(default)]
struct ListQuery {
    open_only: bool,
    offset: usize,
    limit: Option<usize>,
}

#[derive(Deserialize)]
struct ReadQuery {
    #[serde(default)]
    view: View,
    branch: Option<String>,
}

pub fn router(service: Arc<Service>) -> Router {
    let factory = Arc::clone(&service);
    let mcp = StreamableHttpService::new(
        move || Ok(McpServer::new(Arc::clone(&factory))),
        Arc::new(NeverSessionManager::default()),
        StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true)
            .disable_allowed_hosts(),
    );
    Router::new()
        .route_service(rules::MCP_PATH, mcp)
        .route(rules::HEALTH_PATH, get(|| async { rules::HEALTHY }))
        .route(rules::SESSIONS_PATH, get(list))
        .route(rules::STATS_PATH, get(stats))
        .route(rules::SESSION_ROUTE, get(read))
        .with_state(service)
        .layer(middleware::from_fn(guard))
}

async fn list(State(service): State<Arc<Service>>, Query(query): Query<ListQuery>) -> Response {
    respond(service.sessions_page(
        query.open_only,
        query.offset,
        query.limit.unwrap_or(rules::PAGE_DEFAULT),
    ))
}

async fn stats(State(service): State<Arc<Service>>) -> Response {
    respond(service.stats())
}

async fn read(
    State(service): State<Arc<Service>>,
    Path(id): Path<String>,
    Query(query): Query<ReadQuery>,
) -> Response {
    respond(service.show(Some(&id), query.view, query.branch.as_deref()))
}

fn respond(answer: Answer) -> Response {
    let status = if answer.refused.is_some() {
        StatusCode::NOT_FOUND
    } else {
        StatusCode::OK
    };
    (status, answer.text).into_response()
}

async fn guard(request: Request, next: Next) -> Response {
    let headers = request.headers();
    let host = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .or_else(|| {
            request
                .uri()
                .authority()
                .map(|authority| authority.as_str())
        });
    let host_ok = host.is_some_and(is_loopback_authority);
    let origin_ok = headers
        .get(header::ORIGIN)
        .is_none_or(|value| value.to_str().is_ok_and(is_loopback_origin));
    if host_ok && origin_ok {
        next.run(request).await
    } else {
        (StatusCode::FORBIDDEN, rules::FORBIDDEN).into_response()
    }
}

pub fn is_loopback_authority(authority: &str) -> bool {
    let host = match authority.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or_default(),
        None if authority.matches(':').count() == 1 => {
            authority.split(':').next().unwrap_or_default()
        }
        None => authority,
    };
    rules::LOOPBACK_NAMES
        .iter()
        .any(|name| host.eq_ignore_ascii_case(name))
}

fn is_loopback_origin(origin: &str) -> bool {
    origin
        .split_once("://")
        .map(|(_, rest)| rest.split('/').next().unwrap_or_default())
        .is_some_and(is_loopback_authority)
}

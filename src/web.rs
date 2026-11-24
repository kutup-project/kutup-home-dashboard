use std::collections::BTreeMap;
use std::sync::Arc;

use axum::extract::State;
use axum::http::{HeaderValue, header};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::trace::TraceLayer;

use crate::checker::{SharedStatus, now};
use crate::config::{Check, Config};

#[derive(Clone)]
pub struct AppState {
    pub cfg: Arc<Config>,
    pub status: SharedStatus,
}

/// JSON API under /api for the static frontend in `web/`; optionally serves the built frontend too.
pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route("/services", get(api_services))
        .route("/status", get(api_status))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ));

    let mut app = Router::new()
        .nest("/api", api)
        .route("/healthz", get(|| async { "ok" }));
    if let Some(dir) = &state.cfg.static_dir {
        let files = ServeDir::new(dir).fallback(ServeFile::new(dir.join("index.html")));
        app = app.fallback_service(
            tower::ServiceBuilder::new()
                .layer(SetResponseHeaderLayer::if_not_present(
                    header::CACHE_CONTROL,
                    HeaderValue::from_static("no-cache"),
                ))
                .service(files),
        );
    }
    app.with_state(state)
        .layer(TraceLayer::new_for_http())
        .layer(header_layer(
            header::CONTENT_SECURITY_POLICY,
            "default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; script-src 'self'; \
             connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
        ))
        .layer(header_layer(header::X_CONTENT_TYPE_OPTIONS, "nosniff"))
        .layer(header_layer(header::REFERRER_POLICY, "no-referrer"))
}

fn header_layer(
    name: header::HeaderName,
    value: &'static str,
) -> SetResponseHeaderLayer<HeaderValue> {
    SetResponseHeaderLayer::overriding(name, HeaderValue::from_static(value))
}

#[derive(Serialize)]
struct ServicesResponse<'a> {
    title: &'a str,
    groups: Vec<GroupOut<'a>>,
}

#[derive(Serialize)]
struct GroupOut<'a> {
    name: &'a str,
    services: Vec<ServiceOut<'a>>,
}

#[derive(Serialize)]
struct ServiceOut<'a> {
    key: String,
    name: &'a str,
    desc: Option<&'a str>,
    url: Option<&'a str>,
    /// host[:port] of the link, for display
    host: Option<&'a str>,
    checked: bool,
    optional: bool,
}

/// The configured layout: groups and their service cards (no live state).
async fn api_services(State(st): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::to_value(services_of(&st.cfg)).unwrap_or_default())
}

fn services_of(cfg: &Config) -> ServicesResponse<'_> {
    ServicesResponse {
        title: &cfg.title,
        groups: cfg
            .groups
            .iter()
            .map(|g| GroupOut {
                name: &g.name,
                services: g
                    .services
                    .iter()
                    .map(|s| ServiceOut {
                        key: s.key(),
                        name: &s.name,
                        desc: s.desc.as_deref(),
                        url: s.url.as_deref(),
                        host: s.url.as_deref().map(host),
                        checked: !matches!(s.check(), Ok(Check::None)),
                        optional: s.optional,
                    })
                    .collect(),
            })
            .collect(),
    }
}

#[derive(Serialize)]
struct ServiceStatus {
    /// "up", "down", "off" (optional machine that is down) or "pending" (no check yet)
    state: &'static str,
    latency_ms: Option<i64>,
    checked_at: Option<i64>,
    /// English wording of what the last check found ("HTTP 200", "timeout")
    detail: Option<String>,
    /// Stable code of that finding, translated by the web interface; None for older rows
    code: Option<String>,
    /// Named values for the translation (`{"status": 503}`)
    params: Option<serde_json::Value>,
    uptime_24h: Option<f64>,
    hourly: Vec<Option<f64>>,
}

#[derive(Serialize)]
struct StatusResponse {
    generated_at: i64,
    services: BTreeMap<String, ServiceStatus>,
}

async fn api_status(State(st): State<AppState>) -> impl IntoResponse {
    let map = st.status.read().await;
    let services = st
        .cfg
        .services()
        .filter(|s| !matches!(s.check(), Ok(Check::None)))
        .map(|s| {
            let key = s.key();
            let cur = map.get(&key).cloned().unwrap_or_default();
            let state = match cur.up {
                None => "pending",
                Some(true) => "up",
                Some(false) if s.optional => "off",
                Some(false) => "down",
            };
            let status = ServiceStatus {
                state,
                latency_ms: cur.latency_ms,
                checked_at: cur.checked_at,
                detail: cur.detail,
                code: cur.code,
                params: cur.params,
                uptime_24h: cur.uptime_24h,
                hourly: cur.hourly,
            };
            (key, status)
        })
        .collect();
    Json(StatusResponse {
        generated_at: now(),
        services,
    })
}

/// "https://nas.example.com:8443/ui" -> "nas.example.com:8443"
fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.split(['/', '?', '#']).next().unwrap_or(rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_part() {
        assert_eq!(
            host("https://nas.example.com:8443/#v1"),
            "nas.example.com:8443"
        );
        assert_eq!(host("https://dash.example.net"), "dash.example.net");
    }

    #[test]
    fn services_layout() {
        let cfg = crate::config::parse(
            "title='T'\n[[group]]\nname='G'\n[[group.service]]\nname='A b'\nurl='https://a:1/x'\n\
             [[group.service]]\nname='C'\nurl='https://c'\ncheck='none'\n",
        )
        .unwrap();
        let out = services_of(&cfg);
        let s = &out.groups[0].services;
        assert_eq!(
            (s[0].key.as_str(), s[0].host, s[0].checked),
            ("a-b", Some("a:1"), true)
        );
        assert!(!s[1].checked);
    }
}

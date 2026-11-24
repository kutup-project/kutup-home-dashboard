use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::{Map, Value};
use sqlx::SqlitePool;
use tokio::net::TcpStream;
use tokio::sync::RwLock;
use tokio::task::JoinSet;
use tokio::time::{MissedTickBehavior, interval, timeout};
use tracing::{debug, info, warn};

use crate::config::{Check, Config, Target};
use crate::db::{self, CheckRow};

#[derive(Debug, Clone, Default, Serialize)]
pub struct Status {
    pub up: Option<bool>,
    pub latency_ms: Option<i64>,
    pub checked_at: Option<i64>,
    pub detail: Option<String>,
    pub code: Option<String>,
    pub params: Option<Value>,
    pub uptime_24h: Option<f64>,
    pub hourly: Vec<Option<f64>>,
}

pub type SharedStatus = Arc<RwLock<HashMap<String, Status>>>;

struct Clients {
    strict: reqwest::Client,
    insecure: reqwest::Client,
}

impl Clients {
    fn new(timeout: Duration) -> anyhow::Result<Self> {
        let build = |insecure: bool| {
            reqwest::Client::builder()
                .timeout(timeout)
                .connect_timeout(timeout)
                // a redirect (e.g. to a login page) already means the service answers
                .redirect(reqwest::redirect::Policy::none())
                .user_agent(concat!("kutup-home/", env!("CARGO_PKG_VERSION")))
                .danger_accept_invalid_certs(insecure)
                .build()
        };
        Ok(Self {
            strict: build(false)?,
            insecure: build(true)?,
        })
    }
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or_default()
}

/// Runs forever: checks all targets every `check_interval_secs`, stores results, refreshes the status.
pub async fn run(cfg: Arc<Config>, pool: SqlitePool, status: SharedStatus) {
    let clients = match Clients::new(cfg.timeout()) {
        Ok(c) => Arc::new(c),
        Err(e) => {
            warn!("cannot build HTTP client, checks disabled: {e:#}");
            return;
        }
    };
    let targets: Vec<Arc<Target>> = cfg.targets().into_iter().map(Arc::new).collect();
    info!(
        targets = targets.len(),
        interval_s = cfg.check_interval_secs,
        "checker started"
    );

    if let Err(e) = restore(&pool, &status).await {
        warn!("could not load previous results: {e:#}");
    }

    let mut tick = interval(cfg.interval());
    tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut last_prune = 0;
    loop {
        tick.tick().await;
        if let Err(e) = round(&cfg, &pool, &status, &clients, &targets).await {
            warn!("check round failed: {e:#}");
        }
        let ts = now();
        if ts - last_prune >= 3600 {
            last_prune = ts;
            match db::prune(&pool, ts - i64::from(cfg.retention_days) * 86_400).await {
                Ok(n) if n > 0 => info!(rows = n, "pruned old checks"),
                Ok(_) => {}
                Err(e) => warn!("prune failed: {e:#}"),
            }
        }
    }
}

async fn restore(pool: &SqlitePool, status: &SharedStatus) -> anyhow::Result<()> {
    let rows = db::latest(pool).await?;
    let mut map = status.write().await;
    for r in rows {
        let s = map.entry(r.service).or_default();
        s.up = Some(r.up);
        s.latency_ms = r.latency_ms;
        s.checked_at = Some(r.ts);
        s.detail = r.detail;
        s.code = r.code;
        s.params = r.params;
    }
    drop(map);
    refresh_stats(pool, status, now()).await
}

async fn round(
    cfg: &Config,
    pool: &SqlitePool,
    status: &SharedStatus,
    clients: &Arc<Clients>,
    targets: &[Arc<Target>],
) -> anyhow::Result<()> {
    let mut set = JoinSet::new();
    for t in targets {
        let (t, clients, limit) = (t.clone(), clients.clone(), cfg.timeout());
        set.spawn(async move { probe(&clients, &t, limit).await });
    }
    let mut rows = Vec::with_capacity(targets.len());
    while let Some(res) = set.join_next().await {
        match res {
            Ok(row) => rows.push(row),
            Err(e) => warn!("probe task failed: {e}"),
        }
    }

    db::insert(pool, &rows).await?;
    {
        let mut map = status.write().await;
        for r in &rows {
            let s = map.entry(r.service.clone()).or_default();
            s.up = Some(r.up);
            s.latency_ms = r.latency_ms;
            s.checked_at = Some(r.ts);
            s.detail = r.detail.clone();
            s.code = r.code.clone();
            s.params = r.params.clone();
        }
    }
    refresh_stats(pool, status, now()).await?;
    debug!(
        checked = rows.len(),
        down = rows.iter().filter(|r| !r.up).count(),
        "round done"
    );
    Ok(())
}

async fn refresh_stats(pool: &SqlitePool, status: &SharedStatus, now: i64) -> anyhow::Result<()> {
    let uptime = db::uptime_since(pool, now - 86_400).await?;
    let mut hourly = db::hourly(pool, now).await?;
    let mut map = status.write().await;
    for (key, s) in map.iter_mut() {
        s.uptime_24h = uptime.get(key).copied();
        s.hourly = hourly.remove(key).unwrap_or_else(|| vec![None; db::HOURS]);
    }
    Ok(())
}

/// What one check found.
///
/// `code` is stable and is what the web interface shows, translated (`checks.<code>` in its
/// locale files); `text` is the English wording for the database, logs and API clients; `params`
/// are named values a translation may use (`{{status}}`). A new finding needs a new code and an
/// entry in every locale file, and nothing else.
#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub code: &'static str,
    pub text: String,
    pub params: Map<String, Value>,
}

impl Finding {
    fn new(code: &'static str, text: impl Into<String>) -> Self {
        Finding {
            code,
            text: text.into(),
            params: Map::new(),
        }
    }
    fn param(mut self, name: &str, value: impl Into<Value>) -> Self {
        self.params.insert(name.into(), value.into());
        self
    }
}

async fn probe(clients: &Clients, t: &Target, limit: Duration) -> CheckRow {
    let ts = now();
    let start = Instant::now();
    let result: Result<Finding, Finding> = match &t.check {
        Check::Http(url) => {
            let client = if t.insecure {
                &clients.insecure
            } else {
                &clients.strict
            };
            match timeout(limit, client.get(url).send()).await {
                Ok(Ok(resp)) if resp.status().is_server_error() => {
                    Err(http_status(resp.status().as_u16()))
                }
                Ok(Ok(resp)) => Ok(http_status(resp.status().as_u16())),
                Ok(Err(e)) => {
                    debug!(service = %t.key, "http check error: {e:?}");
                    Err(http_error(&e))
                }
                Err(_) => Err(Finding::new("timeout", "timeout")),
            }
        }
        Check::Tcp(addr) => match timeout(limit, TcpStream::connect(addr.as_str())).await {
            Ok(Ok(_)) => Ok(Finding::new("port_open", "port open")),
            Ok(Err(e)) => Err(tcp_error(&e)),
            Err(_) => Err(Finding::new("timeout", "timeout")),
        },
        Check::None => Err(Finding::new("not_checked", "not checked")),
    };
    let latency_ms = Some(start.elapsed().as_millis() as i64);
    let (up, finding) = match result {
        Ok(f) => (true, f),
        Err(f) => (false, f),
    };
    CheckRow {
        service: t.key.clone(),
        ts,
        up,
        latency_ms: up.then_some(latency_ms).flatten(),
        detail: Some(finding.text),
        code: Some(finding.code.into()),
        params: (!finding.params.is_empty()).then_some(Value::Object(finding.params)),
    }
}

fn http_status(status: u16) -> Finding {
    Finding::new("http_status", format!("HTTP {status}")).param("status", status)
}

fn http_error(e: &reqwest::Error) -> Finding {
    if e.is_timeout() {
        Finding::new("timeout", "timeout")
    } else if e.is_connect() {
        // includes refused, unreachable and TLS/certificate failures
        let text = format!("{e:?}").to_lowercase();
        if text.contains("certificate") {
            Finding::new("tls_certificate", "TLS certificate error")
        } else {
            Finding::new("connection_failed", "connection failed")
        }
    } else {
        Finding::new("request_failed", "request failed")
    }
}

fn tcp_error(e: &std::io::Error) -> Finding {
    use std::io::ErrorKind;
    let text = e.kind().to_string();
    match e.kind() {
        ErrorKind::ConnectionRefused => Finding::new("connection_refused", text),
        ErrorKind::HostUnreachable => Finding::new("host_unreachable", text),
        ErrorKind::NetworkUnreachable => Finding::new("network_unreachable", text),
        ErrorKind::TimedOut => Finding::new("timeout", text),
        _ => Finding::new("connection_failed", text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn findings_carry_code_text_and_params() {
        let f = http_status(503);
        assert_eq!((f.code, f.text.as_str()), ("http_status", "HTTP 503"));
        assert_eq!(
            Value::Object(f.params),
            serde_json::json!({ "status": 503 })
        );
        let refused = std::io::Error::from(std::io::ErrorKind::ConnectionRefused);
        assert_eq!(tcp_error(&refused).code, "connection_refused");
        let other = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert_eq!(tcp_error(&other).code, "connection_failed");
    }

    #[test]
    fn every_check_code_has_a_text_in_the_web_interface() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut codes = std::collections::BTreeSet::new();
        for e in std::fs::read_dir(root.join("src")).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == "rs") {
                let text = std::fs::read_to_string(&p).unwrap();
                let call = "Finding::new(\"";
                for (i, _) in text.match_indices(call) {
                    let rest = &text[i + call.len()..];
                    let code = &rest[..rest.find('"').unwrap()];
                    if !code.is_empty() && code.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
                    {
                        codes.insert(code.to_string());
                    }
                }
            }
        }
        assert!(codes.len() >= 10, "found only {codes:?}");
        let en = std::fs::read_to_string(root.join("web/src/locales/en.ts")).unwrap();
        let start = en.find("  checks: {").expect("checks section in en.ts");
        let section = &en[start..start + en[start..].find("\n  },").unwrap()];
        let missing: Vec<_> = codes
            .iter()
            .filter(|c| !section.contains(&format!("\n    {c}: ")))
            .collect();
        assert!(
            missing.is_empty(),
            "no text in web/src/locales/en.ts for: {missing:?}"
        );
    }
}

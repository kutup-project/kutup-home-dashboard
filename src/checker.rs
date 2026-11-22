use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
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

async fn probe(clients: &Clients, t: &Target, limit: Duration) -> CheckRow {
    let ts = now();
    let start = Instant::now();
    let result: Result<String, String> = match &t.check {
        Check::Http(url) => {
            let client = if t.insecure {
                &clients.insecure
            } else {
                &clients.strict
            };
            match timeout(limit, client.get(url).send()).await {
                Ok(Ok(resp)) if resp.status().is_server_error() => {
                    Err(format!("HTTP {}", resp.status().as_u16()))
                }
                Ok(Ok(resp)) => Ok(format!("HTTP {}", resp.status().as_u16())),
                Ok(Err(e)) => {
                    debug!(service = %t.key, "http check error: {e:?}");
                    Err(http_error(&e))
                }
                Err(_) => Err("timeout".into()),
            }
        }
        Check::Tcp(addr) => match timeout(limit, TcpStream::connect(addr.as_str())).await {
            Ok(Ok(_)) => Ok("port open".into()),
            Ok(Err(e)) => Err(e.kind().to_string()),
            Err(_) => Err("timeout".into()),
        },
        Check::None => Err("not checked".into()),
    };
    let latency_ms = Some(start.elapsed().as_millis() as i64);
    let (up, detail) = match result {
        Ok(d) => (true, d),
        Err(d) => (false, d),
    };
    CheckRow {
        service: t.key.clone(),
        ts,
        up,
        latency_ms: up.then_some(latency_ms).flatten(),
        detail: Some(detail),
    }
}

fn http_error(e: &reqwest::Error) -> String {
    if e.is_timeout() {
        "timeout".into()
    } else if e.is_connect() {
        // includes refused, unreachable and TLS/certificate failures
        let text = format!("{e:?}").to_lowercase();
        if text.contains("certificate") {
            "TLS certificate error".into()
        } else {
            "connection failed".into()
        }
    } else {
        "request failed".into()
    }
}

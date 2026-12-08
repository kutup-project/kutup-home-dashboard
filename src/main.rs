//! kutup-home: a small home dashboard.
//!
//! Serves one page with links to home services, checks them on an interval (HTTP or TCP)
//! and keeps the results in SQLite for uptime history.

mod checker;
mod config;
mod db;
mod web;

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Context;
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};
use tracing::info;
use tracing_subscriber::EnvFilter;

const USAGE: &str = "usage: kutup-home [CONFIG]
       kutup-home --help | --version

CONFIG defaults to $KUTUP_HOME_CONFIG, then /etc/kutup-home/config.toml.";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    match std::env::args_os().nth(1).as_deref().and_then(std::ffi::OsStr::to_str) {
        Some("-h" | "--help") => {
            println!("{USAGE}");
            return Ok(());
        }
        Some("-V" | "--version") => {
            println!("kutup-home {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        _ => {}
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("kutup_home=info,tower_http=warn")),
        )
        .init();

    let path: PathBuf = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("KUTUP_HOME_CONFIG").map(PathBuf::from))
        .unwrap_or_else(|| "/etc/kutup-home/config.toml".into());
    let cfg = Arc::new(config::load(&path)?);

    let pool = db::open(&cfg.db)
        .await
        .with_context(|| format!("opening database {}", cfg.db.display()))?;
    let status = checker::SharedStatus::default();
    tokio::spawn(checker::run(cfg.clone(), pool.clone(), status.clone()));

    let app = web::router(web::AppState {
        cfg: cfg.clone(),
        status,
    });
    let listener = TcpListener::bind(cfg.listen)
        .await
        .with_context(|| format!("binding {}", cfg.listen))?;
    info!(listen = %cfg.listen, config = %path.display(), "kutup-home running");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown())
        .await?;

    pool.close().await;
    info!("stopped");
    Ok(())
}

async fn shutdown() {
    let mut term = signal(SignalKind::terminate()).expect("install SIGTERM handler");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = term.recv() => {}
    }
}

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};

/// Number of hourly buckets kept in the status (last 24 hours, oldest first).
pub const HOURS: usize = 24;

#[derive(Debug, Clone)]
pub struct CheckRow {
    pub service: String,
    pub ts: i64,
    pub up: bool,
    pub latency_ms: Option<i64>,
    /// English wording of what the check found ("HTTP 200", "timeout"), for logs and older rows.
    pub detail: Option<String>,
    /// Stable code of the finding, translated by the web interface (`checks.<code>`).
    pub code: Option<String>,
    /// Named values the translation uses (`{"status": 503}`).
    pub params: Option<serde_json::Value>,
}

pub async fn open(path: &Path) -> anyhow::Result<SqlitePool> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        tokio::fs::create_dir_all(dir).await?;
    }
    let opts = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .busy_timeout(Duration::from_secs(5));
    let pool = SqlitePoolOptions::new()
        .max_connections(4)
        .connect_with(opts)
        .await?;
    sqlx::migrate!().run(&pool).await?;
    Ok(pool)
}

pub async fn insert(pool: &SqlitePool, rows: &[CheckRow]) -> sqlx::Result<()> {
    let mut tx = pool.begin().await?;
    for r in rows {
        sqlx::query(
            "INSERT INTO checks (service, ts, up, latency_ms, detail, code, params)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&r.service)
        .bind(r.ts)
        .bind(r.up)
        .bind(r.latency_ms)
        .bind(&r.detail)
        .bind(&r.code)
        .bind(r.params.as_ref().map(|p| p.to_string()))
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

/// Latest check per service (used to fill the status right after a restart).
pub async fn latest(pool: &SqlitePool) -> sqlx::Result<Vec<CheckRow>> {
    type Row = (
        String,
        i64,
        bool,
        Option<i64>,
        Option<String>,
        Option<String>,
        Option<String>,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT c.service, c.ts, c.up, c.latency_ms, c.detail, c.code, c.params FROM checks c
         JOIN (SELECT service, MAX(ts) AS ts FROM checks GROUP BY service) m
           ON m.service = c.service AND m.ts = c.ts",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(service, ts, up, latency_ms, detail, code, params)| CheckRow {
                service,
                ts,
                up,
                latency_ms,
                detail,
                code,
                params: params.and_then(|p| serde_json::from_str(&p).ok()),
            },
        )
        .collect())
}

/// Share of successful checks per service since `since` (0.0 ..= 1.0).
pub async fn uptime_since(pool: &SqlitePool, since: i64) -> sqlx::Result<HashMap<String, f64>> {
    let rows: Vec<(String, f64)> =
        sqlx::query_as("SELECT service, AVG(up) FROM checks WHERE ts >= ? GROUP BY service")
            .bind(since)
            .fetch_all(pool)
            .await?;
    Ok(rows.into_iter().collect())
}

/// Uptime per hour for the last `HOURS` hours (index HOURS-1 = current hour); None = no data.
pub async fn hourly(
    pool: &SqlitePool,
    now: i64,
) -> sqlx::Result<HashMap<String, Vec<Option<f64>>>> {
    let first = now / 3600 - (HOURS as i64 - 1);
    let rows: Vec<(String, i64, f64)> = sqlx::query_as(
        "SELECT service, ts / 3600 AS h, AVG(up) FROM checks WHERE ts >= ? GROUP BY service, h",
    )
    .bind(first * 3600)
    .fetch_all(pool)
    .await?;
    let mut out: HashMap<String, Vec<Option<f64>>> = HashMap::new();
    for (service, h, avg) in rows {
        let idx = h - first;
        if (0..HOURS as i64).contains(&idx) {
            out.entry(service).or_insert_with(|| vec![None; HOURS])[idx as usize] = Some(avg);
        }
    }
    Ok(out)
}

pub async fn prune(pool: &SqlitePool, before: i64) -> sqlx::Result<u64> {
    let res = sqlx::query("DELETE FROM checks WHERE ts < ?")
        .bind(before)
        .execute(pool)
        .await?;
    Ok(res.rows_affected())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(service: &str, ts: i64, up: bool) -> CheckRow {
        CheckRow {
            service: service.into(),
            ts,
            up,
            latency_ms: Some(5),
            detail: None,
            code: None,
            params: None,
        }
    }

    #[tokio::test]
    async fn stats_and_prune() {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!().run(&pool).await.unwrap();

        let now = 1_000 * 3600 + 1800; // half past some hour
        insert(
            &pool,
            &[
                row("a", now - 60, true),
                row("a", now, false),
                row("b", now - 3600, true),
                row("a", 10, true),
            ],
        )
        .await
        .unwrap();

        let up = uptime_since(&pool, now - 86_400).await.unwrap();
        assert_eq!(up["a"], 0.5);
        assert_eq!(up["b"], 1.0);

        let h = hourly(&pool, now).await.unwrap();
        assert_eq!(h["a"][HOURS - 1], Some(0.5));
        assert_eq!(h["b"][HOURS - 2], Some(1.0));
        assert_eq!(h["b"][HOURS - 1], None);

        let latest = latest(&pool).await.unwrap();
        let a = latest.iter().find(|r| r.service == "a").unwrap();
        assert!(!a.up && a.ts == now);

        let finding = CheckRow {
            detail: Some("HTTP 503".into()),
            code: Some("http_status".into()),
            params: Some(serde_json::json!({ "status": 503 })),
            ..row("c", now, false)
        };
        insert(&pool, &[finding]).await.unwrap();
        let latest = super::latest(&pool).await.unwrap();
        let c = latest.iter().find(|r| r.service == "c").unwrap();
        assert_eq!(c.code.as_deref(), Some("http_status"));
        assert_eq!(c.params, Some(serde_json::json!({ "status": 503 })));

        assert_eq!(prune(&pool, now - 86_400).await.unwrap(), 1);
    }

    /// A database written by the previous sqlx line (0.8.6, at commit 8299254: two rounds of
    /// checks) must open as it is: the applied migration still matches its recorded checksum
    /// and the rows read back.
    #[tokio::test]
    async fn opens_a_database_written_with_sqlx_0_8() {
        let dir = std::env::temp_dir().join(format!("kutup-home-sqlx08-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("old.db");

        let raw = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(
                SqliteConnectOptions::new()
                    .filename(&path)
                    .create_if_missing(true),
            )
            .await
            .unwrap();
        sqlx::raw_sql(include_str!("../tests/fixtures/sqlx-0.8.sql"))
            .execute(&raw)
            .await
            .unwrap();
        raw.close().await;

        let pool = open(&path).await.expect("migrations validate");
        let applied: Vec<(i64, bool)> =
            sqlx::query_as("SELECT version, success FROM _sqlx_migrations ORDER BY version")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(
            applied,
            vec![(1, true), (2, true)],
            "only the new migration applied"
        );

        let mut latest = latest(&pool).await.unwrap();
        latest.sort_by(|a, b| a.service.cmp(&b.service));
        assert_eq!(latest.len(), 2);
        let (down, up) = (&latest[0], &latest[1]);
        assert_eq!(
            (down.service.as_str(), down.ts, down.up),
            ("down", 1795370146, false)
        );
        assert_eq!(
            (down.latency_ms, down.detail.as_deref()),
            (None, Some("connection refused"))
        );
        // written before codes existed: the interface falls back to the English detail
        assert_eq!((&down.code, &down.params), (&None, &None));
        assert_eq!(
            (up.up, up.latency_ms, up.detail.as_deref()),
            (true, Some(1), Some("HTTP 200"))
        );
        let uptime = uptime_since(&pool, 0).await.unwrap();
        assert_eq!((uptime["up"], uptime["down"]), (1.0, 0.0));

        // and it stays writable
        insert(&pool, &[row("up", 1795370156, true)]).await.unwrap();
        assert_eq!(prune(&pool, 1795370140).await.unwrap(), 2);
        pool.close().await;
        let _ = std::fs::remove_dir_all(&dir);
    }
}

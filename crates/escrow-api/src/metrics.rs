//! Prometheus text metrics: in-process counters for what this API handled, plus gauges read from the database.

use escrow_db::Db;
use escrow_engine::worker::{HousekeepingStats, HousekeepingStep};
use std::{
    fmt::Write,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
};

#[derive(Default)]
pub struct Metrics {
    pub http_requests: AtomicU64,
    pub http_server_errors: AtomicU64,
    pub http_rate_limited: AtomicU64,
    pub webhooks_accepted: AtomicU64,
    pub webhooks_duplicate: AtomicU64,
    pub webhooks_rejected: AtomicU64,
    pub logins: AtomicU64,
    pub wallets_linked: AtomicU64,
    /// Shared with the worker, which does the housekeeping. A default value counts nothing.
    pub housekeeping: Arc<HousekeepingStats>,
}

impl Metrics {
    pub fn inc(c: &AtomicU64) {
        c.fetch_add(1, Relaxed);
    }

    pub async fn render(&self, db: &Db) -> String {
        let mut out = String::new();
        let mut counter = |name: &str, help: &str, v: u64| {
            let _ = writeln!(out, "# HELP {name} {help}\n# TYPE {name} counter\n{name} {v}");
        };
        counter("skillescrow_http_requests_total", "HTTP requests handled", self.http_requests.load(Relaxed));
        counter("skillescrow_http_server_errors_total", "HTTP 5xx responses", self.http_server_errors.load(Relaxed));
        counter("skillescrow_http_rate_limited_total", "Requests rejected by the rate limiter", self.http_rate_limited.load(Relaxed));
        counter("skillescrow_webhooks_accepted_total", "GitHub webhooks accepted and queued", self.webhooks_accepted.load(Relaxed));
        counter("skillescrow_webhooks_duplicate_total", "GitHub webhook redeliveries ignored", self.webhooks_duplicate.load(Relaxed));
        counter("skillescrow_webhooks_rejected_total", "Webhooks with a bad signature or body", self.webhooks_rejected.load(Relaxed));
        counter("skillescrow_logins_total", "Completed GitHub sign-ins", self.logins.load(Relaxed));
        counter("skillescrow_wallets_linked_total", "Wallets linked", self.wallets_linked.load(Relaxed));

        type Read = fn(&HousekeepingStats, HousekeepingStep) -> u64;
        let housekeeping: [(&str, &str, Read); 2] = [
            ("skillescrow_housekeeping_purged_total", "Rows removed by housekeeping, by step", HousekeepingStats::purged),
            ("skillescrow_housekeeping_failures_total", "Housekeeping steps that failed, by step", HousekeepingStats::failed),
        ];
        for (name, help, read) in housekeeping {
            let _ = writeln!(out, "# HELP {name} {help}\n# TYPE {name} counter");
            for step in HousekeepingStep::ALL {
                let _ = writeln!(out, "{name}{{step=\"{}\"}} {}", step.name(), read(&self.housekeeping, step));
            }
        }

        let mut gauge = |name: &str, help: &str, rows: Vec<(String, i64)>| {
            let _ = writeln!(out, "# HELP {name} {help}\n# TYPE {name} gauge");
            for (label, v) in rows {
                let _ = if label.is_empty() { writeln!(out, "{name} {v}") } else { writeln!(out, "{name}{{{label}}} {v}") };
            }
        };
        let by = |sql: &'static str, key: &'static str| async move {
            let rows: Vec<(String, i64)> = sqlx::query_as(sql).fetch_all(&db.pool).await.unwrap_or_default();
            rows.into_iter().map(|(s, n)| (format!("{key}=\"{s}\""), n)).collect::<Vec<_>>()
        };
        gauge("skillescrow_bounties", "Bounties by status", by("SELECT status, count(*) FROM bounties GROUP BY status", "status").await);
        gauge("skillescrow_payouts", "Payouts by status", by("SELECT status, count(*) FROM payouts GROUP BY status", "status").await);
        gauge("skillescrow_jobs", "Background jobs by status", by("SELECT status, count(*) FROM jobs GROUP BY status", "status").await);
        let lag: Option<i32> = sqlx::query_scalar("SELECT ledger FROM indexer_cursors WHERE id = 'bounty_escrow'")
            .fetch_optional(&db.pool)
            .await
            .ok()
            .flatten();
        gauge(
            "skillescrow_indexer_ledger",
            "Last ledger the indexer has reached",
            lag.map(|l| vec![(String::new(), i64::from(l))]).unwrap_or_default(),
        );
        out
    }
}

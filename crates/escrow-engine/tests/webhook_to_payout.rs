//! #409: one merge webhook followed end to end with the fakes wired together:
//! webhook job -> payout queued -> relayer submits and confirms -> indexer sees the release -> card and "Paid" comment jobs.

mod common;

use async_trait::async_trait;
use common::*;
use escrow_chain::{ChainError, ReleaseSigner, TxOutcome};
use escrow_core::BountyStatus;
use escrow_db::{MIGRATOR, bounties, jobs, payouts};
use escrow_engine::{
    indexer::poll_once,
    jobs as kinds,
    ops::AlertSender,
    worker::{WorkerDeps, handle_job},
};
use escrow_payouts::{RetryTable, relayer_pass};
use escrow_testkit::seed;
use serde_json::json;
use sqlx::PgPool;
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// Records the payout status the database holds at each relayer step.
struct Relayer {
    pool: PgPool,
    seen: Mutex<Vec<String>>,
}

impl Relayer {
    async fn note(&self) {
        let s = payouts::for_bounty(&self.pool, 4).await.unwrap().unwrap().status;
        self.seen.lock().unwrap().push(s);
    }
}

#[async_trait]
impl ReleaseSigner for Relayer {
    fn address(&self) -> String {
        addr(9)
    }
    async fn submit_release(&self, _bounty_id: u64, _winner: &str) -> Result<String, ChainError> {
        self.note().await;
        Ok("ab".repeat(32))
    }
    async fn wait_for_tx(&self, _hash: &str) -> Result<TxOutcome, ChainError> {
        self.note().await;
        Ok(TxOutcome::Success)
    }
    async fn balance_xlm(&self) -> Result<f64, ChainError> {
        Ok(100.0)
    }
}

/// Runs every due job in queue order, as one worker would; returns the kinds it ran.
async fn drain(w: &WorkerDeps) -> Vec<String> {
    let mut ran = vec![];
    while let Some(job) = jobs::claim(&w.db.pool, &kinds::ALL_KINDS, 60).await.unwrap() {
        handle_job(w, &job).await.unwrap_or_else(|e| panic!("job {} ({}) failed: {e}", job.id, job.kind));
        jobs::complete(&w.db.pool, job.id).await.unwrap();
        ran.push(job.kind);
    }
    ran
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_merge_webhook_ends_in_a_confirmed_payout_a_paid_card_and_a_paid_comment(pool: PgPool) {
    let started = Instant::now();
    let w = World::new(pool.clone());
    seed::repo(&w.db).await;
    w.gh.set_issue(seed::REPO, 3, "Retry failed HTTP requests", "## Acceptance criteria\n- Retries up to 3 times");
    let mut b = seed::B::new(4, 3);
    b.deadline = chrono::DateTime::from_timestamp(chrono::Utc::now().timestamp() + 14 * 86_400, 0).unwrap();
    seed::bounty(&w.db, &b).await;
    sqlx::query("UPDATE bounties SET token = $2 WHERE id = $1").bind(4).bind(TOKEN_XLM).execute(&pool).await.unwrap();
    w.chain.put(4, seed::MAINTAINER_WALLET, BountyStatus::Open, true, None);
    let winner = addr(2);
    seed::user(&w.db, 900, "dev", Some(&winner)).await;

    let worker = WorkerDeps {
        db: w.db.clone(),
        dispatch: w.dispatch(None),
        sync: w.sync(),
        reviews: None,
        chain: w.chain.clone(),
        relayer: None,
        alerts: Arc::new(AlertSender::new(None, Duration::from_secs(60))),
        github_configured: true,
        min_relayer_xlm: 50.0,
        grace: chrono::Duration::hours(72),
    };

    // 1. the merge webhook arrives and is queued, then the worker handles it
    let merged = json!({
        "action": "closed", "installation": { "id": seed::INSTALLATION },
        "repository": { "id": seed::REPO_ID, "full_name": seed::REPO },
        "pull_request": { "id": 100, "number": 7, "body": "Closes #3", "draft": false, "merged": true,
            "merged_at": "2026-11-03T10:00:00Z", "state": "closed", "head": { "sha": "abc1234" },
            "user": { "id": 900, "login": "dev", "type": "User" } }
    });
    kinds::enqueue_webhook(&pool, "delivery-1", "pull_request", &merged).await.unwrap();
    assert_eq!(drain(&worker).await, [kinds::WEBHOOK]);
    let p = payouts::for_bounty(&pool, 4).await.unwrap().unwrap();
    assert_eq!((p.status.as_str(), p.winner_address.as_deref(), p.pr_number), ("QUEUED", Some(winner.as_str()), 7));

    // 2. the relayer submits the release and waits for it
    let relayer = Relayer { pool: pool.clone(), seen: Mutex::default() };
    assert_eq!(relayer_pass(&w.payouts(), &relayer, &mut RetryTable::default(), Instant::now()).await.unwrap(), 1);
    let p = payouts::for_bounty(&pool, 4).await.unwrap().unwrap();
    let mut statuses = relayer.seen.lock().unwrap().clone();
    statuses.push(p.status.clone());
    assert_eq!(statuses, ["QUEUED", "SUBMITTED", "CONFIRMED"], "payout status at submit, at wait, after");
    assert_eq!(p.tx_hash.as_deref(), Some("ab".repeat(32).as_str()));
    assert!(w.gh.comments().is_empty(), "nothing is announced before the chain says so");

    // 3. the indexer sees the release event, closes the bounty and queues the GitHub follow-ups
    w.chain.set_status(4, BountyStatus::Released);
    w.events.push_page(vec![released(4, &winner, &addr(9), 105, 1)], &event_id(105, 1), 105);
    assert_eq!(poll_once(&w.indexer()).await.unwrap().applied, 1);
    assert_eq!(bounties::get(&pool, 4).await.unwrap().unwrap().status(), BountyStatus::Released);
    assert_eq!(payouts::for_bounty(&pool, 4).await.unwrap().unwrap().status, "CONFIRMED", "the indexer keeps it confirmed");

    // 4. the worker refreshes the card, then posts the "Paid" comment on the PR
    assert_eq!(drain(&worker).await, [kinds::CARD_REFRESH, kinds::PAYOUT_ANNOUNCE]);
    let comments = w.gh.comments();
    assert_eq!(comments.len(), 2, "{comments:?}");
    assert_eq!(comments[0].issue, 3, "the card goes on the issue");
    assert!(comments[0].body.contains("✅ Paid"), "{}", comments[0].body);
    assert_eq!(comments[1].issue, 7, "the paid comment goes on the PR");
    assert!(comments[1].body.starts_with("**Paid 4.85 XLM to @dev.**"), "{}", comments[1].body);
    assert!(w.gh.with(|s| s.labels.is_empty()), "the bounty label is dropped once paid");

    // nothing is left queued
    assert!(drain(&worker).await.is_empty());
    assert!(started.elapsed() < Duration::from_secs(5), "took {:?}", started.elapsed());
}

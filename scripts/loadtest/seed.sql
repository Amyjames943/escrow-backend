-- Seed data for the public read load test (scripts/loadtest/public-read.js, #410).
--
-- 20 repos, 10 000 bounties (70% OPEN, the rest spread over the closed states), two linked PRs
-- per bounty with one AI review each, and a payout on every RELEASED bounty. Shaped like a busy
-- production instance so the list query's filters and the detail query's joins do real work.
--
-- Run it against a THROWAWAY, already-migrated database (`escrowd migrate`). It refuses to run
-- on a database that already has bounties, so it can never mix with real data.
--   psql "$DATABASE_URL" -v ON_ERROR_STOP=1 -f scripts/loadtest/seed.sql

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM bounties) THEN
    RAISE EXCEPTION 'bounties is not empty: seed only a throwaway load-test database';
  END IF;
END $$;

BEGIN;

INSERT INTO installations (id, account_login, account_type) VALUES (1, 'loadtest', 'Organization');

INSERT INTO repos (id, installation_id, full_name, is_private)
SELECT r, 1, 'loadtest/repo-' || r, false FROM generate_series(1, 20) r;

INSERT INTO bounties (
  id, repo_id, issue_number, issue_title, issue_url, maintainer, maintainer_github_id,
  token, amount, fee_bps, deadline, relayer_allowed, status, fund_tx, created_at, last_event_id
)
SELECT
  i,
  1 + i % 20,
  i,
  'Load test issue ' || i || CASE WHEN i % 7 = 0 THEN ' parser crash' ELSE ' feature request' END,
  'https://github.com/loadtest/repo-' || (1 + i % 20) || '/issues/' || i,
  'GMAINTAINERLOADTEST',
  1000 + i % 50,
  CASE WHEN i % 3 = 0 THEN 'CXLMLOADTEST' ELSE 'CUSDCLOADTEST' END,
  (10 + i % 500)::numeric * 10000000,
  300,
  now() + make_interval(days => 1 + i % 60),
  true,
  CASE
    WHEN i % 10 < 7 THEN 'OPEN'
    WHEN i % 10 = 7 THEN 'RELEASED'
    WHEN i % 10 = 8 THEN 'REFUNDED'
    WHEN i % 20 = 9 THEN 'DISPUTED'
    ELSE 'RESOLVED'
  END,
  'fundtx' || i,
  now() - make_interval(mins => i),
  lpad(i::text, 19, '0') || '-0000000001'
FROM generate_series(1, 10000) i;

INSERT INTO pull_requests (id, number, author_github_id, author_login, head_sha, state, merged_at)
SELECT b * 10 + k, 100000 + b * 2 + k, 2000 + (b + k) % 300, 'dev' || (b + k) % 300, md5((b * 10 + k)::text),
       CASE WHEN k = 0 AND b % 10 = 7 THEN 'merged' ELSE 'open' END,
       CASE WHEN k = 0 AND b % 10 = 7 THEN now() ELSE NULL END
FROM generate_series(1, 10000) b, generate_series(0, 1) k;

INSERT INTO pull_request_bounties (pr_id, bounty_id)
SELECT b * 10 + k, b FROM generate_series(1, 10000) b, generate_series(0, 1) k;

INSERT INTO ai_reviews (id, pr_id, head_sha, model, verdict, score, result, input_tokens, output_tokens)
SELECT 'rev' || p.id, p.id, p.head_sha, 'loadtest', 'likely_meets', 80,
       '{"summary": "seeded review", "criteria": []}'::jsonb, 4000, 600
FROM pull_requests p;

INSERT INTO payouts (id, bounty_id, pr_number, winner_github_id, winner_address, status, idempotency_key, tx_hash)
SELECT 'pay' || b.id, b.id, 100000 + b.id * 2, 2000 + b.id % 300, 'GWINNERLOADTEST', 'CONFIRMED', 'loadtest-' || b.id, 'tx' || b.id
FROM bounties b WHERE b.status = 'RELEASED';

COMMIT;

ANALYZE;

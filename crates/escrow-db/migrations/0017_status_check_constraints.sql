-- Status / verdict columns must only hold values the Rust enums can parse. Without a CHECK, a bug
-- or a manual edit can store anything and `status()` then panics.
--
-- Values are kept in sync with:
--   escrow_core::{BountyStatus, PayoutStatus, DisputeStatus}  (crates/escrow-core/src/status.rs)
--   escrow_ai::schema::Verdict                                 (crates/escrow-ai/src/schema.rs)
-- A unit test in crates/escrow-db/src/models.rs fails when an enum variant is added without a
-- matching change here (and when this file lists a value the enums do not know).

-- ---- ai_reviews.verdict: no CHECK yet (the "review status" column) ----
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM ai_reviews
     WHERE verdict NOT IN ('likely_meets', 'partially_meets', 'does_not_meet', 'needs_human')
  ) THEN
    RAISE EXCEPTION 'ai_reviews.verdict has values outside Verdict; fix those rows before the CHECK is added';
  END IF;
END $$;

ALTER TABLE ai_reviews DROP CONSTRAINT IF EXISTS ai_reviews_verdict_check;
ALTER TABLE ai_reviews ADD CONSTRAINT ai_reviews_verdict_check
  CHECK (verdict IN ('likely_meets', 'partially_meets', 'does_not_meet', 'needs_human'));

-- ---- bounties.status: validate, then (re)assert the CHECK from the enum ----
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM bounties
     WHERE status NOT IN ('OPEN', 'RELEASED', 'REFUNDED', 'DISPUTED', 'RESOLVED')
  ) THEN
    RAISE EXCEPTION 'bounties.status has values outside BountyStatus; fix those rows before the CHECK is added';
  END IF;
END $$;

ALTER TABLE bounties DROP CONSTRAINT IF EXISTS bounties_status_check;
ALTER TABLE bounties ADD CONSTRAINT bounties_status_check
  CHECK (status IN ('OPEN', 'RELEASED', 'REFUNDED', 'DISPUTED', 'RESOLVED'));

-- ---- payouts.status ----
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM payouts
     WHERE status NOT IN ('PENDING_WALLET', 'QUEUED', 'SUBMITTED', 'CONFIRMED', 'FAILED', 'AWAITING_MAINTAINER')
  ) THEN
    RAISE EXCEPTION 'payouts.status has values outside PayoutStatus; fix those rows before the CHECK is added';
  END IF;
END $$;

ALTER TABLE payouts DROP CONSTRAINT IF EXISTS payouts_status_check;
ALTER TABLE payouts ADD CONSTRAINT payouts_status_check
  CHECK (status IN ('PENDING_WALLET', 'QUEUED', 'SUBMITTED', 'CONFIRMED', 'FAILED', 'AWAITING_MAINTAINER'));

-- ---- disputes.status ----
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM disputes
     WHERE status NOT IN ('requested', 'opened_onchain', 'resolved', 'rejected')
  ) THEN
    RAISE EXCEPTION 'disputes.status has values outside DisputeStatus; fix those rows before the CHECK is added';
  END IF;
END $$;

ALTER TABLE disputes DROP CONSTRAINT IF EXISTS disputes_status_check;
ALTER TABLE disputes ADD CONSTRAINT disputes_status_check
  CHECK (status IN ('requested', 'opened_onchain', 'resolved', 'rejected'));

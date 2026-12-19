-- Repositories (and installations) can be suspended by the GitHub App; keep the timestamp so the
-- API can hide them and the sync loop can unsuspend.
--
-- Formerly numbered 0009 (shared with 0009_payout_failure_notified.sql). Renumbered to 0016; run
-- scripts/repair-migration-versions.sql on databases that applied the old 0009_* name.

ALTER TABLE repos ADD COLUMN IF NOT EXISTS suspended_at TIMESTAMPTZ;
CREATE INDEX IF NOT EXISTS repos_suspended ON repos (suspended_at) WHERE suspended_at IS NOT NULL;

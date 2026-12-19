-- Persist relayer backoff so backing-off payouts do not starve newer ones and survive restarts.
ALTER TABLE payouts ADD COLUMN IF NOT EXISTS next_attempt_at TIMESTAMPTZ;
CREATE INDEX IF NOT EXISTS payouts_due ON payouts (created_at) WHERE status IN ('QUEUED', 'SUBMITTED');

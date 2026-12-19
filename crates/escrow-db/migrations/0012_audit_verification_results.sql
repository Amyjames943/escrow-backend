-- Store audit chain verification results for operator visibility
CREATE TABLE audit_verification_results (
  id                BIGSERIAL PRIMARY KEY,
  verified_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
  status            TEXT NOT NULL CHECK (status IN ('ok', 'failed')),
  error_message     TEXT,
  details           JSONB NOT NULL DEFAULT '{}'
);

-- Newest result first, for the "latest verification" lookup. (Postgres rejects a subquery in an
-- index predicate, so the original partial unique index could never be created.)
CREATE INDEX audit_verification_latest ON audit_verification_results (verified_at DESC);

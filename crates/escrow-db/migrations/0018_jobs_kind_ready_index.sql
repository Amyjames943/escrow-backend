-- Serve jobs::claim's `kind = ANY($1)` filter ordered by `(run_at, id)` without scanning a backlog
-- of other job kinds (e.g. queued reviews when AI is disabled on a worker).
CREATE INDEX IF NOT EXISTS jobs_kind_ready ON jobs (kind, run_at, id) WHERE status IN ('queued', 'running');

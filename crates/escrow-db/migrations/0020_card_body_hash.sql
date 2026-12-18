-- sha256 (hex) of the last card body written to GitHub, so a refresh that renders the same text skips
-- the edit call (API quota, watcher notifications). NULL means "unknown": the next refresh edits.
ALTER TABLE bounties ADD COLUMN IF NOT EXISTS card_body_sha256 TEXT;

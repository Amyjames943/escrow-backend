# Rate-limit observability

Every 429 response includes a whole-second `Retry-After` value so clients can
back off without parsing the response body. Shared-store failures should be
measured and logged at most once per minute; route classes must document their
fail-open or fail-closed choice. Concurrent limiter tests should cover one-key
contention, pruning, and the configured memory bound. Audit entries should also
carry the request id used to correlate an operator action with API logs.

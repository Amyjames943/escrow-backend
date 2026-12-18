# Configuration and parser safety

Installation webhook payloads must contain a non-empty account before they can
be persisted; missing or incomplete accounts are payload errors and must not
overwrite a known login with empty strings.

The public contract configuration should use a shared short-lived in-process
cache with stale-on-error behaviour, and card rendering should have property
coverage for idempotence, UTF-8 validity, and the maximum card size.

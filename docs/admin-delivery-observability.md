# Admin delivery observability

Public bounty details expose whether AI reviews are enabled so users do not
wait for a review that a repository has opted out of. Admin audit and webhook
delivery views should use stable keyset cursors, filter by actor/event/status,
and retain job and side-effect identifiers for operator investigations.

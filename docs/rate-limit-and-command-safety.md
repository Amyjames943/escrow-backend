# Rate-limit and command safety

Shared request limits should use a sliding estimate at fixed-window boundaries
so a client cannot burst a full budget on both sides of a window rollover. The
database update remains atomic, and user/repository bounty-intent limits should
be configuration-backed with friendly responses when exhausted.

The `/bounty` parser is an untrusted input boundary and needs panic-free fuzz
coverage. The rust-backend build must also keep its public batch loaders and
`Detail` ownership semantics aligned so the default branch remains buildable.

# Webhook parsing safety

Webhook payloads are untrusted and can be large. Dispatch deserializes directly
from the borrowed JSON value so each delivery does not allocate a second copy.

Fuzz coverage for command, criteria, card, and reference parsing should assert
that arbitrary input never panics, stays within the card size cap, and emits no
references outside the supported closing-keyword forms. The handled-event list
should remain covered by a test so queue filtering and dispatch arms cannot
drift apart.

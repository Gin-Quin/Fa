---
status: backlog
priority: Non classée
area: References
tags:
  - checks
  - types
  - calls
  - references
---

# Pinpoint chained receivers in REF013

**`REF013` names the whole callee for a receiver of several members (held-references, 2026-11-25).** `table[0].cells.push(advance(table))` says `table[0].cells.push` is held: the receiver has no node of its own in a flattened member chain; the message wants `table[0].cells`.

[References held across operations](../todo.md#References%20held%20across%20operations)

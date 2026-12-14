---
status: backlog
priority: Non classée
area: Performance
tags:
  - native
  - concurrency
  - checks
  - performance
---

# Reduce native task lender overhead

**The lender links cost `deep.fa` 27% and 16% peak memory natively (native-lender-cancel, 2026-12-09; accepted by the lead for soundness).**
The task header grew from 32 to 64 bytes (lender, borrower list, links); `deep.fa` 0.85 s on the base against 1.09 s. The architect's note: the dropped list can reuse `lent_next` once a marked task has left its lender's list (8 bytes); measure a smaller header (a borrower list only for tasks that lend) against `deep.fa`.

[4. Performance](../todo.md#4.%20Performance)

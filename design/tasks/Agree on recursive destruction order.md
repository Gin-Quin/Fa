---
status: backlog
priority: Non classée
milestone: alpha
area: References
tags:
  - ownership
  - references
  - recursion
---

# Agree on recursive destruction order

**Agree on recursive destruction order.** In `design/reviews/repros/safety3-records/order.foreign.fa`, Bun drops the innermost child first (5, 6, 3, 4), native follows the last edge iteratively (3, 4, 5, 6). Both drop the root fields last (1, 2). See [reverse field order](../../documentation/advanced/concurrency.md#javascript).

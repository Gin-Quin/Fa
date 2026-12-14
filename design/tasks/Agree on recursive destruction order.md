---
status: backlog
priority: Non classée
area: References
tags:
  - ownership
  - references
  - recursion
---

# Agree on recursive destruction order

**Agree on recursive destruction order.** In `design/reviews/repros/safety3-records/order.foreign.fa`, Bun drops the innermost child first (5, 6, 3, 4), native follows the last edge iteratively (3, 4, 5, 6). Both drop the root fields last (1, 2). See [reverse field order](../../documentation/advanced/concurrency.md#javascript).

[Writable views and variadics](../todo.md#Writable%20views%20and%20variadics)

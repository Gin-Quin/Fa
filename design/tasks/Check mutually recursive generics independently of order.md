---
status: backlog
priority: Non classée
area: Generics
tags:
  - checks
  - calls
  - types
  - generics
  - recursion
---

# Check mutually recursive generics independently of order

**Two generic functions that call each other get `E-TYPE-1` at one call or the other depending on their order.** "an `Item` is not accepted where an `Item` is expected". Program: `design/reviews/repros/module-values-final/review-1/permute.py` (scenario `generic`).

[Flow checks and effect paths](../todo.md#Flow%20checks%20and%20effect%20paths)

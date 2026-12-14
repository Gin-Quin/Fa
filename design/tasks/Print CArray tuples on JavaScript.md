---
status: backlog
priority: Non classée
area: Calls
tags:
  - javascript
  - collections
  - calls
---

# Print CArray tuples on JavaScript

**JavaScript prints a tuple inside a `CArray` as an array.** `[["y", [2]]]` on Bun, `[("y", [2])]` natively; inside an `Array` both print `[("x", [1])]`. Program: `design/reviews/repros/native-leftovers/review-2/tuple-printing.fa`.

[Calls, callbacks and generic lifetimes](../todo.md#Calls,%20callbacks%20and%20generic%20lifetimes)

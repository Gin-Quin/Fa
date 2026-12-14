---
status: backlog
priority: Non classée
area: References
tags:
  - native
  - tests
  - types
  - references
  - recursion
---

# Test recursive members of wider native unions

**Test a recursive member of a wider union on native.** Even without a conversion, `design/reviews/repros/safety3-records/union-test.foreign.fa` prints `1 false` on native and the expected `1 true` on Bun. Match the recursive member's tag when testing the record type.

[Writable views and variadics](../todo.md#Writable%20views%20and%20variadics)

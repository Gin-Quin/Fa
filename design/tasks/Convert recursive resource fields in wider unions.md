---
status: backlog
priority: Non classée
area: References
tags:
  - ownership
  - types
  - unions
  - references
  - recursion
---

# Convert recursive resource fields in wider unions

**Convert recursive resource fields in wider unions.** `design/reviews/repros/safety3-records/union-edge.foreign.fa` is refused with `MEM003`. Narrow the recursive member and preserve its tag even alongside an integer. Bun used to omit drop 4 and native ran it late. The transfer should drop 2 and 4 and the program should print `1 true`.

[Writable views and variadics](../todo.md#Writable%20views%20and%20variadics)

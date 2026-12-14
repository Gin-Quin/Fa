---
status: backlog
priority: Non classée
area: Tasks
tags:
  - ownership
  - calls
  - types
  - tasks
---

# Release temporary resources after argument conversion

**On JavaScript, a temporary resource read through `.value.toString()` in an argument is never destroyed.** `(try make(value)).value.toString()` as an argument of a detached start: natively `drop 6`, Bun never (`(try make(6)).value` alone is destroyed). Not tried outside a detached start. `design/reviews/repros/js-detached-leftovers/review-1/contexts.foreign.fa` (`failing(6)`).

[Detached calls and argument lifetime](../todo.md#Detached%20calls%20and%20argument%20lifetime)

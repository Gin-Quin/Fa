---
status: todo
priority: P3
area: Tasks
tags:
  - calls
  - ownership
  - concurrency
  - tasks
  - javascript
---

# Release earlier detached arguments on control flow exits

**On JavaScript, an argument of a detached start left by `continue`, `break` or `return` never destroys what the call took.**
`start pair(Resource { value = 60 + value }, make(value) catch _error => { continue })`: natively `drop 60` (and `drop 70`, `drop 80` for `break`, `return`), Bun never. The `catch` of js-detached-leftovers covers errors only. `design/reviews/repros/js-detached-leftovers/review-1/throws-loops.foreign.fa`, `design/reviews/repros/js-detached-leftovers/review-1/throws-async.foreign.fa`.

[Detached calls and argument lifetime](../todo.md#Detached%20calls%20and%20argument%20lifetime)

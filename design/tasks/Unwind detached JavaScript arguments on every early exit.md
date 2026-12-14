---
status: todo
priority: P3
milestone: alpha
area: Tasks
tags:
  - calls
  - ownership
  - concurrency
  - tasks
  - javascript
---

# Unwind detached JavaScript arguments on every early exit

If argument evaluation exits before a detached start takes ownership, destroy each acquired argument once in reverse evaluation order.

**On JavaScript, an argument of a detached start left by `continue`, `break` or `return` never destroys what the call took.**
`start pair(Resource { value = 60 + value }, make(value) catch _error => { continue })`: natively `drop 60` (and `drop 70`, `drop 80` for `break`, `return`), Bun never. The `catch` of js-detached-leftovers covers errors only. `design/reviews/repros/js-detached-leftovers/review-1/throws-loops.foreign.fa`, `design/reviews/repros/js-detached-leftovers/review-1/throws-async.foreign.fa`.

**On JavaScript, a detached start whose argument throws destroys what it took in the order of the parameters, not of evaluation.**
`start triple(third = Resource { value = 7 }, second = Resource { value = 8 }, first = try make(0))`: natively `drop 8`, `drop 7`, Bun `drop 7`, `drop 8` (`destroy_taken_on_error` uses `faDetach`'s order; reversing the taking order would get a variadic's elements wrong). Each destroy runs once. `design/reviews/repros/js-detached-leftovers/review-1/throws-forms.foreign.fa` (`named`).

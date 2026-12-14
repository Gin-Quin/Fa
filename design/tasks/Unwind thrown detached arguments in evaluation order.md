---
status: todo
priority: P3
area: Tasks
tags:
  - calls
  - concurrency
  - ownership
  - tasks
  - javascript
---

# Unwind thrown detached arguments in evaluation order

**On JavaScript, a detached start whose argument throws destroys what it took in the order of the parameters, not of evaluation.**
`start triple(third = Resource { value = 7 }, second = Resource { value = 8 }, first = try make(0))`: natively `drop 8`, `drop 7`, Bun `drop 7`, `drop 8` (`destroy_taken_on_error` uses `faDetach`'s order; reversing the taking order would get a variadic's elements wrong). Each destroy runs once. `design/reviews/repros/js-detached-leftovers/review-1/throws-forms.foreign.fa` (`named`).

[Detached calls and argument lifetime](../todo.md#Detached%20calls%20and%20argument%20lifetime)

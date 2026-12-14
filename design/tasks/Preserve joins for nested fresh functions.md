---
status: backlog
priority: Non classée
area: Tasks
tags:
  - concurrency
  - checks
  - ownership
  - tasks
---

# Preserve joins for nested fresh functions

**A fresh function nested in a value splits a join (false refusal; review 2 of cancelled-fresh-tasks, 2026-12-10; the architect's Risk 3).**
`FnSig::fresh` (a fact of direct calls only) is in the identity of a function value's type: `types/union.rs` drops it from a union's function members, but not from a function type inside another type, so `if flag { { make = spawn } } else { { make = stopped } }` is `E-IF-2` ("a `{ make: () => Task<Integer> }` and a `{ make: () => Task<Integer> }`"), where the base accepts it (`design/reviews/repros/cancelled-fresh-tasks/review-2/nested-function-types.fa`). The same held before for functions with a fresh reference result. General fix: drop `fresh` from a function's type where its name is read as a value, read it at a direct call from the declaration's own type, and delete the `union.rs` rule.

[Returned tasks and cancellation](../todo.md#Returned%20tasks%20and%20cancellation)

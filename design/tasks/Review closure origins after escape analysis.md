---
status: backlog
priority: Non classée
area: Closures
tags:
  - checks
  - concurrency
  - closures
---

# Review closure origins after escape analysis

**Closure origins that may no longer decide (closure escape, task 3, 2026-12-02).**
With the completions deleted, the closure origins of `record_value_origins`, `may_carry_closure` (`holds_move_only` with `Holds::Closure`) and task 18's propagation of a parameter through locals may only time `MEM004` and `REF023` for closures that copy already. Remove them one mechanism per commit, each checked by the error counts per code and by the verdicts of the review programs through a single walk (the `build` example) as well as `fa check`: task 3 showed that `fa`'s second walk can hide a missing flow.

[Escaping functions and stored tasks](../todo.md#Escaping%20functions%20and%20stored%20tasks)

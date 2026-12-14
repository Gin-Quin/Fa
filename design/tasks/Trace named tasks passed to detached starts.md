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

# Trace named tasks passed to detached starts

**A detached `start` given a named task is refused for tasks the name no longer holds or never held (`CONC017`, a sound false refusal; review 1 of detached-owned-task-borrows, 2026-12-11).**
The detached path takes the borrows of every task `tasks_from` finds for the argument: for a `mutable`, every value it was given (its first task over `local`, awaited, then `inner = start compute(3)`, `start report(inner)`: refused; `certain_tasks` doesn't end a reassigned `mutable`'s task either); for a pattern binding (`while let task = tasks.pop()`), every pending task of the function (an unrelated `let other = start upload(local)`, awaited later in the scope: refused). The same fallback is what refuses the sound case (`tasks = [start upload(local)]`, the popped task moved into the detached start), so only a precise binding-to-source link would accept these; only when a program needs it. `design/reviews/repros/detached-owned-task-borrows/mutable-reassigned.foreign.fa`, `design/reviews/repros/detached-owned-task-borrows/pattern-binding.foreign.fa`.

[Task ownership and requirements](../todo.md#Task%20ownership%20and%20requirements)

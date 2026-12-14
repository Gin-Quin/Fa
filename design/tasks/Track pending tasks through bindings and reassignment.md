---
status: backlog
priority: Non classée
milestone: beta
area: Tasks
tags:
  - patterns
  - concurrency
  - references
  - tasks
  - checks
  - ownership
---

# Track pending tasks through bindings and reassignment

Follow which tasks a binding actually holds when a callee may keep them or a detached start takes them. Preserve the refusal when the task really does borrow a local.

**A pattern or `catch` binding designates every placed pending task (false refusal, sound; task-borrows-every-holder review 1, 2026-12-09).**
Giving such a binding of a type that may carry a task to a declared function (`hold_given_tasks`) holds every placed pending task outside, so a write after their block is `REF013`. It should designate the tasks of its subject (none for a parameter), every pending task only when the subject is unknown, as a `for` variable does since task-borrows-module-effects (`design/reviews/repros/task-borrows-every-holder/review-1/f4-generic-item.fa` is accepted since then).

**A detached `start` given a named task is refused for tasks the name no longer holds or never held (`CONC017`, a sound false refusal; review 1 of detached-owned-task-borrows, 2026-12-11).**
The detached path takes the borrows of every task `tasks_from` finds for the argument: for a `mutable`, every value it was given (its first task over `local`, awaited, then `inner = start compute(3)`, `start report(inner)`: refused; `certain_tasks` doesn't end a reassigned `mutable`'s task either); for a pattern binding (`while let task = tasks.pop()`), every pending task of the function (an unrelated `let other = start upload(local)`, awaited later in the scope: refused). The same fallback is what refuses the sound case (`tasks = [start upload(local)]`, the popped task moved into the detached start), so only a precise binding-to-source link would accept these; only when a program needs it. `design/reviews/repros/detached-owned-task-borrows/mutable-reassigned.foreign.fa`, `design/reviews/repros/detached-owned-task-borrows/pattern-binding.foreign.fa`.

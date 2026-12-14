---
status: backlog
priority: Non classée
area: Tasks
tags:
  - concurrency
  - references
  - ownership
  - tasks
---

# Release borrows of forwarded tasks

**A wrapper passing a task through holds its borrows forever (false refusal, sound, on `main` too; found by task-borrows-call-outputs, 2026-12-09).**
`function withTimeout = (task: Task<Integer>): Task<Integer> => task` (or `=> start timed(task)`), then `let result = await withTimeout(start upload(values))` and `values.push(4)`: `REF013`. The call makes no borrow of its own (its parameter is a task, not a place), so `certain_tasks` of the call is empty and the `await` ends nothing; the given task stays pending until the function returns. The call's certain tasks should include those of a `Task` argument the callee returns. Program: `design/reviews/repros/task-borrows-call-outputs/wrapper.fa`.

[Ownership, explicit copies, Set and with](../todo.md#Ownership,%20explicit%20copies,%20Set%20and%20with)

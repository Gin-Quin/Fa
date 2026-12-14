---
status: backlog
priority: Non classée
area: Tasks
tags:
  - concurrency
  - collections
  - references
  - tasks
---

# Track tasks removed from module arrays

**After `await take()` at module level, where `take` pops a task from a module-level array, the next write to the array is `REF013`.**
`workers.push(start work())`, `console.log(await take())`, `workers.push(…)`: "`workers` is modified by the task started on line 14, which may still run", also when `take` drops the task without awaiting it (`design/reviews/repros/cancelled-fresh-tasks/engineer/module-take-ref013.fa`). The fixture `cancel-outside-flow.fa` gives each scenario its own array for it.

[Returned tasks and cancellation](../todo.md#Returned%20tasks%20and%20cancellation)

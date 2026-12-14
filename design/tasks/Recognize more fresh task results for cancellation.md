---
status: backlog
priority: Non classée
area: Tasks
tags:
  - concurrency
  - ownership
  - references
  - tasks
  - cancellation
---

# Recognize more fresh task results for cancellation

**Follow-ups of cancelled-fresh-tasks (2026-12-10; the architect's "Follow-up" in `fa-lead/reports/architect-cancelled-outside-flow.md`).**
False refusals the rule keeps: a function returning one of its `Task` parameters (`same(start …)`), a self-recursive spawner (`ping`/`pong` in `task-borrows-escape.fa`), a function value (`let make = spawn`), a task of a task (`await outer`), a `when` value.

[Returned tasks and cancellation](../todo.md#Returned%20tasks%20and%20cancellation)

---
status: backlog
priority: Non classée
area: Tasks
tags:
  - javascript
  - concurrency
  - tasks
---

# Evaluate omitted defaults at start time on JavaScript

**A kept start on JavaScript delays an omitted default until its first turn.**
In `design/reviews/repros/safety4-before/created.fa`, cancelling the task before it runs skips the default's call to `create()`. Native prints `new` before `cancelled`, Bun only `cancelled`. Bind defaults at task creation, as required by [concurrency](../../documentation/advanced/concurrency.md).

[Returned tasks and cancellation](../todo.md#Returned%20tasks%20and%20cancellation)

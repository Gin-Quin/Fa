---
status: backlog
priority: Non classée
area: Tasks
tags:
  - native
  - concurrency
  - calls
  - tasks
  - cancellation
---

# Cancel returned tasks on native

**Natively, cancelling the task a call gives back is refused.** `tasks.take(0).cancel()`: Bun runs it (`1 0`), native stops at build with "this place is not supported by the native backend yet" (the receiver of `Task#cancel` must be a place); naming the task first runs. Program: `design/reviews/repros/native-started-views-leftovers/engineer/cancel-call-result.fa`.

[Returned tasks and cancellation](../todo.md#Returned%20tasks%20and%20cancellation)

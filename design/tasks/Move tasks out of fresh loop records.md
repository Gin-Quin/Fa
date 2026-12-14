---
status: backlog
priority: Non classée
milestone: beta
area: Tasks
tags:
  - concurrency
  - ownership
  - types
  - tasks
---

# Move tasks out of fresh loop records

**Moving a task from a fresh loop-local record is refused.**
In `design/reviews/repros/safety2-fields/move-next-iteration.fa`, `let task = holder.only` reports `MEM002` on its own move. Each iteration creates a new holder before taking the task.

---
status: backlog
priority: Non classée
area: Tasks
tags:
  - concurrency
  - ownership
  - references
  - tasks
---

# Release loop task borrows after group await

**A loop’s task still holds a borrow after its group is awaited.**
In `design/reviews/repros/safety2-joins/loop-sibling.fa`, every `element` is pushed into `tasks`. The write to `values` after awaiting `Task.all(tasks)` still gets `REF013`, even though the join has ended all the tasks.

[Task cleanup and conditional values](../todo.md#Task%20cleanup%20and%20conditional%20values)

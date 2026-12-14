---
status: backlog
priority: Non classée
area: Tasks
tags:
  - concurrency
  - collections
  - ownership
  - tasks
---

# End module array writes after awaiting a task

**An awaited task that stored a task in a module array still counts as changing it (`REF013`; pre-existing, found by js-task-holder-owner, 2026-12-11).**
`moving` pushes `start work("x")` into the module array `moved`; the top level awaits `let mover = start moving()`, then reads `moved.length`: `REF013` "`moved` is modified by the task started on line 10, which may still run", though `mover` has ended and `work` does not change `moved` (with an `Array<Integer>` it is accepted): `design/reviews/repros/js-task-holder-owner/awaited-starter-storing-tasks.fa`. The fixture `task-owned-by-its-holder.fa` reports through a channel around it.

[Task cleanup and conditional values](../todo.md#Task%20cleanup%20and%20conditional%20values)

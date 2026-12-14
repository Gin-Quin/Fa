---
status: backlog
priority: Non classée
area: Tasks
tags:
  - concurrency
  - checks
  - calls
  - tasks
---

# Name kept task parameters in CONC018

**The `CONC018` of a task given to a kept parameter doesn't name the callee (task-kept-parameter, 2026-12-11).**
`put(slot, start upload(local))` says "destroyed while what the task is given to may keep it anywhere"; the message could name `put` and its parameter, as `kept_reason` does for closures (only if it stays under ten lines). A started call given such a task (`start push(channel, start upload(local))`) reports two `CONC018` at the same span (review 1 of task-kept-parameter: `fa-lead/reports/repros/task-kept-parameter/review-1/p5-started.fa` line 25).

[Task ownership and requirements](../todo.md#Task%20ownership%20and%20requirements)

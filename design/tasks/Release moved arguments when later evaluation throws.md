---
status: todo
priority: P3
area: Calls
tags:
  - ownership
  - javascript
  - concurrency
  - calls
---

# Release moved arguments when later evaluation throws

**On JavaScript, a value moved into an argument whose later argument throws is never dropped.**
`let task = start count(2, 100)` then `both(task, try fail(flag))` with `fail(true)` throwing: Bun and Node print `computed 2` after `failed`, native cancels the task. The read that moves a local clears its drop flag (`moving_read`, `generate/resources.rs`) when the argument is evaluated, before the call that takes it, so a throw in between leaves the value to nobody; the same for a resource. Direction: clear the flag at the call (the arguments evaluated into temporaries first), or drop the argument's temporary on a throw, as native's cleanup does. `design/reviews/repros/js-task-one-path-move/started.fa` (`failing`).

[Calls, callbacks and generic lifetimes](../todo.md#Calls,%20callbacks%20and%20generic%20lifetimes)

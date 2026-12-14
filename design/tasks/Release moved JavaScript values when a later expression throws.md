---
status: todo
priority: P3
milestone: alpha
area: Calls
tags:
  - ownership
  - javascript
  - concurrency
  - calls
---

# Release moved JavaScript values when a later expression throws

When an operand moves an owned value, keep responsibility for cleanup until the whole expression transfers ownership. A later exception must destroy the moved value exactly once.

**On JavaScript, a value moved into an argument whose later argument throws is never dropped.**
`let task = start count(2, 100)` then `both(task, try fail(flag))` with `fail(true)` throwing: Bun and Node print `computed 2` after `failed`, native cancels the task. The read that moves a local clears its drop flag (`moving_read`, `generate/resources.rs`) when the argument is evaluated, before the call that takes it, so a throw in between leaves the value to nobody; the same for a resource. Direction: clear the flag at the call (the arguments evaluated into temporaries first), or drop the argument's temporary on a throw, as native's cleanup does. `design/reviews/repros/js-task-one-path-move/started.fa` (`failing`).

**Bun never destroys a local moved by a statement that then fails.** `return (given, try fail(number))` with `fail` throwing: native destroys `given` once on the error path, Bun never (a leak); the same for a local that is not optional. Program: `design/reviews/repros/native-narrowed-move/review-1/failed-statement-twin.foreign.fa`.

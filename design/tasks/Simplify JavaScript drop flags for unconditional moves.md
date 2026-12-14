---
status: backlog
priority: Non classée
area: Calls
tags:
  - javascript
  - ownership
  - concurrency
  - calls
---

# Simplify JavaScript drop flags for unconditional moves

**On JavaScript, a local moved on every path has a drop flag it doesn't need (js-task-one-path-move, 2026-12-11).**
A resource or task local moved somewhere gets `name$owned` and a `try`/`finally` (`own_value`, `generate/resources.rs`), even when every path moves it (`let task = start count(1)` then `await keep(task)`); before js-task-one-path-move a task local had none. Small cost (a boolean, a `try` in a function that is already async). Telling every path apart needs a flow fact "moved on every path" the analyzer doesn't publish; both backends could read it. `design/reviews/repros/js-task-one-path-move/every-path.fa`.

[Calls, callbacks and generic lifetimes](../todo.md#Calls,%20callbacks%20and%20generic%20lifetimes)

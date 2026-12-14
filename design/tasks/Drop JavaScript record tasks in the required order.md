---
status: backlog
priority: Non classée
area: Tasks
tags:
  - javascript
  - concurrency
  - ownership
  - tasks
---

# Drop JavaScript record tasks in the required order

**JavaScript drops tasks inside an object in property order.**
In `design/reviews/repros/safety4-before/whole.foreign.fa`, a consumed object holds two completed tasks. Bun prints `drop 3` then `drop 5` on both cancellation and return, native the reverse. `faDropTasks` traverses `Object.values` in insertion order. Use the declared field order for destruction, including when a task owns the whole object before its first turn.

[Returned tasks and cancellation](../todo.md#Returned%20tasks%20and%20cancellation)

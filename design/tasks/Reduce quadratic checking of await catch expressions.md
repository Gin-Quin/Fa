---
status: backlog
priority: Non classée
area: Performance
tags:
  - concurrency
  - checks
  - performance
---

# Reduce quadratic checking of await catch expressions

**`fa check` is quadratic in the `await … catch` of task locals.**
1500 task locals, each read by `await value catch _ => "cancelled"` (each a `W-ERR-2`: a fresh task can't fail) in one function: `fa check` takes 14 s (debug build), 1.5 s without the `catch` (`python3 design/reviews/repros/js-holds-task-once/generate.py locals 1500 catch`). Profile the analyzer on it (the `catch` analysis or the `W-ERR-2` check) and compute the fact once per function.

[Returned tasks and cancellation](../todo.md#Returned%20tasks%20and%20cancellation)

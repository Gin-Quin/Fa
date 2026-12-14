---
status: backlog
priority: Non classée
area: Performance
tags:
  - closures
  - ownership
  - concurrency
  - performance
---

# Reduce deep copies in started closure environments

**A task started through a closure owning its environment deep-copies every capture (the cost of native-started-value-arguments, 2026-12-09; the orchestrator's question).**
Natively, `started_copy` in `bind_captures` (`lower/closures.rs`) copies each capture under `MODE_STARTED`, so that a task outliving its closure (`launch(make("…"))` returning `start callback(4)`) reads its own: correct, but a closure that outlives its tasks pays the size of its captures per task (`design/reviews/repros/native-started-value-arguments/review-1/cost.fa`: 6.34 s and 1.5 GB instead of 0.09 s). The analyzer refuses the `start do { await callback(5) }` twin with `CONC018` (`design/reviews/repros/native-started-value-arguments/review-1/start-do.fa`) but accepts `start callback(5)`: refusing it the same way (`check/tasks.rs`) would let the line in `bind_captures` go; the adapter's copy (`begin_adapter_task`) stays, since the program can't name an adapter. Or a share instead of a copy: the project "shared immutable function environments" of §0.

[Escaping functions and stored tasks](../todo.md#Escaping%20functions%20and%20stored%20tasks)

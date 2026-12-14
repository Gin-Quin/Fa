---
status: backlog
priority: Non classée
area: Tasks
tags:
  - concurrency
  - ownership
  - calls
  - tasks
  - recursion
---

# Drop unused requirements from recursive task results

**A recursive call returning a task can keep a requirement used only for a copied argument (`CONC017`, sound false refusal, alpha-types, 2026-12-13).**
Until the callee's body is checked, its result may use any of its requirements. A recursive function returning `start double(logger.value)` at its base case therefore cannot give its result to a detached task. A future refinement could settle these facts with the other recursive result borrows. `design/reviews/repros/alpha-types/recursive-requirement.fa`.

[Task ownership and requirements](../todo.md#Task%20ownership%20and%20requirements)

---
status: backlog
priority: Non classée
milestone: beta
area: Tasks
tags:
  - concurrency
  - checks
  - ownership
  - tasks
---

# Allow sum on awaited Task.all results

**`(await Task.all(tasks)).sum()` is `MEM002` (false refusal, on `main` too; found by task-borrows-call-outputs, 2026-12-09).** "`tasks` was moved on line 7" at its only use; `let pages = await Task.all(tasks)` then `pages.sum()` is accepted. Program: `design/reviews/repros/task-borrows-call-outputs/await-group-moved.fa`.

---
status: done
priority: Non classée
milestone: alpha
area: Tasks
tags:
  - ownership
  - concurrency
  - closures
  - tasks
ids:
- E3l
---

# Track tasks borrowing captured locals

Track tasks over captured locals in `do { let owner = …; function spawn = () => start measure(owner); spawn() }`.

Verified on 2026-12-14 at `1a904fba1`. A local function returning `start measure(owner)` now reports `CONC018` at the captured borrow, including when its call is the block’s result. The [diagnostic cases](../../packages/analyzer/tests/cases/advanced/14-async/task-call-outputs-errors.fa) passed, and the [valid cases](../../packages/analyzer/tests/cases/advanced/14-async/task-call-outputs.fa) printed matching results on Bun and native.

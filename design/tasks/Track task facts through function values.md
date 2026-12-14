---
status: done
priority: Non classée
milestone: alpha
area: Tasks
tags:
  - concurrency
  - tasks
ids:
- E3l
---

# Track task facts through function values

A task returned by a function value (`Callee::Value` without a declaration in this file or an interface, `let make = spawn; make(owner)`) carries no fact.

Verified on 2026-12-14 at `1a904fba1`. Calling `make(owner)` through `let make = spawn` now reports `CONC018` when the result leaves the owner’s block. Writing to the owner before awaiting the result reports `REF013`. The [diagnostic cases](../../packages/analyzer/tests/cases/advanced/14-async/task-call-outputs-errors.fa) passed, and the [valid cases](../../packages/analyzer/tests/cases/advanced/14-async/task-call-outputs.fa) printed matching results on Bun and native.

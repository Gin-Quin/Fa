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

# Track tasks inside returned holders

The checks filter on the `Task` type and miss `Holder { task }` returned or used as a block value.

Verified on 2026-12-14 at `1a904fba1`. Returning `Holder { task }` over a local from either a function or a block now reports `CONC018`. Writing to a parameter borrowed by a returned record’s task reports `REF013`. The [diagnostic cases](../../packages/analyzer/tests/cases/advanced/14-async/task-every-holder-errors.fa) passed, and the [valid cases](../../packages/analyzer/tests/cases/advanced/14-async/task-every-holder.fa) printed matching results on Bun and native.

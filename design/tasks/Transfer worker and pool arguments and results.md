---
status: backlog
priority: Non classée
area: Ownership
tags:
  - concurrency
  - collections
  - calls
  - ownership
ids:
- O32c
---

# Transfer worker and pool arguments and results

**O32c — Worker/Pool argument/result transport and exclusive transfer.** Integrate binary state/jobs/results/errors with R's transferred-view/thread-move proofs and final unique policy. ([§3.4, slice 32c](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: concurrency §Values are copied across threads / §Worker pools; memory-management §Closures (Q10).

[Ownership plan and sources](../todo.md#Ownership%20and%20callable%20implementation%20work)

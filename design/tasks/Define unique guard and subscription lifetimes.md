---
status: backlog
priority: Non classée
milestone: alpha
area: Ownership
tags:
  - reactivity
  - concurrency
  - ownership
ids:
- O15
depends-on:
  - "[[Release unclaimed mutex guards returned by JavaScript tasks]]"
  - "[[Reject copies of unique handles and their owners]]"
  - "[[Check moves of unique handles against pending task borrows]]"
  - "[[Close escaped subscriptions at scope exit]]"
  - "[[Implement unique JavaScript resource and task ownership]]"
  - "[[Handle native resource ownership through projections]]"
---

# Define unique guard and subscription lifetimes

**O15 — Unique Guard and Subscription lifetime.**
Preserve H's acquisition identity, loan and disposal scenarios, but drop its counted public handles: one owner, move invalidation, borrowed parameters, `MEM003` on copy, explicit stop and module/worker-realm cleanup exactly once. ([§3.4, slice 15, amended by lead 2026-11-16](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: memory-management §Unique values / §Shared handles; concurrency §Mutexes; reactivity §Stopping a watch. Also audit Worker/WorkerPool/TCP unique hooks under O5/O12/O13/O16; do not restore WIP handle retain/copy semantics.

[Ownership snapshots](../archive/README.md#ownership-snapshots)

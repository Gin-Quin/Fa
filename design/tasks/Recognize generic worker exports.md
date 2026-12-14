---
status: backlog
priority: Non classée
milestone: beta
area: Ownership
tags:
  - concurrency
  - generics
  - types
  - ownership
---

# Recognize generic worker exports

**Generic worker types are not recognized as worker exports.** `WorkerPool<Holder<Integer>>`, where `Holder.worker.fa` exports `type<Item>`, reports E-TYPE-1 before execution. Pre-existing on `3e82f7b9`; the O16a fixtures `modules/worker-pool-state-generic.fa` and `modules/worker-pool-state-dependent.fa` preserve this diagnostic. Recognize instantiated worker exports and add runnable generic positive twins.

[Implementation order and acceptance criteria](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices) · [Ownership snapshots](../archive/README.md#ownership-snapshots)

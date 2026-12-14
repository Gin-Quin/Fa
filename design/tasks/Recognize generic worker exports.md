---
status: backlog
priority: Non classée
area: Ownership
tags:
  - concurrency
  - generics
  - types
  - ownership
---

# Recognize generic worker exports

**Generic worker types are not recognized as worker exports.** `WorkerPool<Holder<Integer>>`, where `Holder.worker.fa` exports `type<Item>`, reports E-TYPE-1 before execution. Pre-existing on `3e82f7b9`; the O16a fixtures `modules/worker-pool-state-generic.fa` and `modules/worker-pool-state-dependent.fa` preserve this diagnostic. Recognize instantiated worker exports and add runnable generic positive twins.

[Ownership plan and sources](../todo.md#Ownership%20and%20callable%20implementation%20work)

---
status: backlog
priority: Non classée
milestone: beta
area: Ownership
tags:
  - concurrency
  - ownership
ids:
- O32b
depends-on:
  - "[[Implement owned Mutex stores]]"
  - "[[Manage shared transport arena lifetimes]]"
---

# Transport binary Mutex and Channel payloads

**O32b — Mutex and Channel binary payloads.** Replace production JSON calls with typed codecs/ownership under lock; preserve Guard loans. ([§3.4, slice 32b](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: concurrency §Channels / §Mutexes / §Implementation details; memory-management §Closures (Guard protection).

[Ownership snapshots](../archive/README.md#ownership-snapshots)

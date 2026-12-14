---
status: backlog
priority: Non classée
milestone: alpha
area: Ownership
tags:
  - concurrency
  - ownership
ids:
- O16
- O16b
depends-on:
  - "[[Remap global Sync payloads]]"
  - "[[Implement unique JavaScript resource and task ownership]]"
  - "[[Handle native resource ownership through projections]]"
---

# Implement owned Mutex stores

**O16 — Mutex stores and WorkerPool state contract.**
Port P concurrency sink/copyability hunks and tests; wire to 5/12/13 operations. ([§3.4, slice 16](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: concurrency §Worker pools; memory-management §Shared handles / §Unique values. Its WorkerPool half (O16a) is done: repeated state copies reject the Unique category, including default state, and publish generic copy constraints. The Mutex owned sink (O16b) remains (triage of P, task 2).

[Ownership snapshots](../archive/README.md#ownership-snapshots)

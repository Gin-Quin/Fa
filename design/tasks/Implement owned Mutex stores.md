---
status: backlog
priority: Non classée
area: Ownership
tags:
  - concurrency
  - ownership
ids:
- O16
- O16b
---

# Implement owned Mutex stores

**O16 — Mutex stores and WorkerPool state contract.**
Port P concurrency sink/copyability hunks and tests; wire to 5/12/13 operations. ([§3.4, slice 16](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: concurrency §Worker pools; memory-management §Shared handles / §Unique values. Its WorkerPool half (O16a) is done: repeated state copies reject the Unique category, including default state, and publish generic copy constraints. The Mutex owned sink (O16b) remains (triage of P, task 2).

[Ownership plan and sources](../todo.md#Ownership%20and%20callable%20implementation%20work)

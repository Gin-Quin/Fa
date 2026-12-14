---
status: backlog
priority: Non classée
milestone: beta
area: Ownership
tags:
  - interpreter
  - codegen
  - ownership
ids:
- O27
depends-on:
  - "[[Resolve hoisted and qualified function aliases]]"
---

# Support compile-time instances and factory constants

**O27 — Compile-time instances and mono factory constants.** Port P comptime/instances + exact typed constant model; make reifier iterative/budgeted and add JS constant consumer. ([§3.4, slice 27](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: generics §Copy conditions; defining-functions §Function expressions; memory-management §Explicit copy.

[Ownership snapshots](../archive/README.md#ownership-snapshots)

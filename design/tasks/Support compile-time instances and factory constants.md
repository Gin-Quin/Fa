---
status: backlog
priority: Non classée
area: Ownership
tags:
  - interpreter
  - codegen
  - ownership
ids:
- O27
---

# Support compile-time instances and factory constants

**O27 — Compile-time instances and mono factory constants.** Port P comptime/instances + exact typed constant model; make reifier iterative/budgeted and add JS constant consumer. ([§3.4, slice 27](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: generics §Copy conditions; defining-functions §Function expressions; memory-management §Explicit copy.

[Ownership plan and sources](../todo.md#Ownership%20and%20callable%20implementation%20work)

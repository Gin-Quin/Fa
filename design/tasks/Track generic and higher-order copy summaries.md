---
status: backlog
priority: Non classée
area: Ownership
tags:
  - generics
  - concurrency
  - references
  - ownership
ids:
- O9
---

# Track generic and higher-order copy summaries

**O9 — Generic and higher-order copy summaries/captures.**
Complete P copying finish on 6–8; fold R worker-transfer discriminator only in its later transfer slice. ([§3.4, slice 9](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: memory-management §Explicit copy / §Closures; generics §Copy conditions; arrays §Slicing and copying; destructuring §Rest. Callback parameters always borrow: reject the WIP arity-based copy gate; apply stores in slice/filter/map/spread/rest/from/toArray/set algebra to structures.

[Ownership plan and sources](../todo.md#Ownership%20and%20callable%20implementation%20work)

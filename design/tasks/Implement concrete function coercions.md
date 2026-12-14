---
status: backlog
priority: Non classée
milestone: alpha
area: Ownership
tags:
  - types
  - ownership
ids:
- O25
depends-on:
  - "[[Forward generic owner and callback capabilities]]"
  - "[[Lower monomorphic with entries and defaults on native]]"
---

# Implement concrete function coercions

**O25 — Concrete Function coercions.** Port P assignability/deep representation rules; rewrite native adapters against new result ABI and JS through static templates. ([§3.4, slice 25](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: structural-typing §Copying narrows, referencing does not; defining-functions §Function types; memory-management §Unique values (Q2/Q7).

[Ownership snapshots](../archive/README.md#ownership-snapshots)

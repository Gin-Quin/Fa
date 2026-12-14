---
status: backlog
priority: Non classée
milestone: alpha
area: Ownership
tags:
  - native
  - ownership
ids:
- O13
depends-on:
  - "[[Count native function environments]]"
---

# Handle native resource ownership through projections

**O13 — Unique Resource conditional/projection ownership on native.**
Reimplement branch flags/backing temporaries and owned projections against current storage/returns. ([§3.4, slice 13](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: memory-management §Unique values / §Last uses and moves / §Lifetimes and destruction; structural-typing §Copying narrows, referencing does not (Q2).

[Ownership snapshots](../archive/README.md#ownership-snapshots)

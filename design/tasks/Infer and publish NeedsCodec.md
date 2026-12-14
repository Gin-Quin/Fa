---
status: backlog
priority: Non classée
milestone: beta
area: Ownership
tags:
  - checks
  - concurrency
  - generics
  - ownership
ids:
- O30
depends-on:
  - "[[Forward generic owner and callback capabilities]]"
---

# Infer and publish NeedsCodec

**O30 — NeedsCodec inference/interface.** Port H wire.rs/maps/hash/remap to P-compatible provenance with permitted static callback scope. ([§3.4, slice 30](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: concurrency §Implementation details; generics §Copy conditions.

[Ownership snapshots](../archive/README.md#ownership-snapshots)

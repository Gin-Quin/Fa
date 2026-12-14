---
status: backlog
priority: Non classée
milestone: beta
area: Ownership
tags:
  - codegen
  - ownership
ids:
- O31
depends-on:
  - "[[Infer and publish NeedsCodec]]"
---

# Generate ahead-of-time data codecs

**O31 — AOT DATA wire generator.** Port H codecs.rs, codec/wire runtime with current strings/Bytes/Set and final owner operations; complete exact concrete leaf categories. ([§3.4, slice 31](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: memory-management §JavaScript; strings/bytes §Implementation details; sets §Standard hashing and equality.

[Ownership snapshots](../archive/README.md#ownership-snapshots)

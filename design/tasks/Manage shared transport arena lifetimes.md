---
status: backlog
priority: Non classée
milestone: beta
area: Ownership
tags:
  - memory
  - ownership
ids:
- O32a
depends-on:
  - "[[Define unique guard and subscription lifetimes]]"
  - "[[Generate ahead-of-time data codecs]]"
---

# Manage shared transport arena lifetimes

**O32a — Shared transport arena/category lifetime.** Reuse H transport allocator only after API/lifetime review; integrate Sync/Function category refs and explicit realm close. ([§3.4, slice 32a](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: memory-management §Shared handles / §Heap blocks made by the compiler; concurrency §Implementation details.

[Ownership snapshots](../archive/README.md#ownership-snapshots)

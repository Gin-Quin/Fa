---
status: backlog
priority: Non classée
area: Ownership
tags:
  - memory
  - ownership
ids:
- O32a
---

# Manage shared transport arena lifetimes

**O32a — Shared transport arena/category lifetime.** Reuse H transport allocator only after API/lifetime review; integrate Sync/Function category refs and explicit realm close. ([§3.4, slice 32a](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: memory-management §Shared handles / §Heap blocks made by the compiler; concurrency §Implementation details.

[Ownership plan and sources](../todo.md#Ownership%20and%20callable%20implementation%20work)

---
status: backlog
priority: Non classée
area: Ownership
tags:
  - memory
  - ownership
---

# Measure ownership category memoization

**A memo of the ownership categories.** `TypeStore::ownership` walks the type at each query (no cache: decision of the lead, 2026-11-25). Its first caller may add a per-run memo if a measurement shows the need, with an invalidation that covers edits of named unions and recursive types and every transitive owner.

[Ownership, explicit copies, Set and with](../todo.md#Ownership,%20explicit%20copies,%20Set%20and%20with)

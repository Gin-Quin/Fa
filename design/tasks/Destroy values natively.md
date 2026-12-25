---
status: backlog
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-4, native, destroy]
ids: []
depends-on:
  - "[[Borrow and move places natively]]"
---

# Destroy values natively

Generate the [cleanup statements](../intermediate-representation.md#cleanup) and the recursive values.

## Scope

- `defer_drop`, `drop`, `drop_if_live` and `finalize`, with one liveness flag per registered local
- `Rec<n>` blocks: creation, access, copy, equality, printing and release without recursion
- `defer_child` and its list of pending children

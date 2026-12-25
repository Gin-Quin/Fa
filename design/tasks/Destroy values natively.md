---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-4, native, destroy]
ids: []
depends-on:
  - "[[Borrow and move places natively]]"
---

# Destroy values natively

Generate the [cleanup statements](../intermediate-representation.md#cleanup).

## Scope

- `defer_drop`, `drop`, `drop_if_live` and `finalize`, with one liveness flag per registered local
- Fields and items moved out of a value before its destructor
- `defer_child` and its list of pending children

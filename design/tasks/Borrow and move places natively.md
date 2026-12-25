---
status: backlog
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-4, native, references]
ids: []
depends-on:
  - "[[Call function values natively]]"
  - "[[Look up sets and maps natively]]"
---

# Borrow and move places natively

Generate the [places of level 3](../intermediate-representation.md#ownership-and-cleanup): references, views, moves and selections.

## Scope

- `borrow`, `reborrow`, guarded references and their absence
- `mut` parameters, with a temporary written back when the types differ
- Moves out of fields and items
- `select` and `resolve` as a path applied to the place of the caller

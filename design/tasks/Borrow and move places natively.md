---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-4, native, references]
ids: []
---

# Borrow and move places natively

Generate the [places of level 3](../intermediate-representation.md#ownership-and-cleanup): references, views, moves and selections.

## Scope

- `borrow`, `reborrow`, guarded references and their absence
- `mut` parameters, with a temporary written back when the types differ
- Moves out of fields and items
- `select` and `resolve`: the selected place, given to the caller as an address or as an offset in its own value

A capture by `borrow` comes with [function values](Call%20function%20values%20natively.md), and a reference to a map entry with [tables](Look%20up%20sets%20and%20maps%20natively.md).

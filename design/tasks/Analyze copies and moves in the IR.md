---
status: blocked
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-3, ownership, ir]
ids: []
depends-on:
  - "[[Represent ownership and cleanup in the IR]]"
  - "[[Resolve places and borrowed references]]"
---

# Analyze copies and moves in the IR

## Acceptance

- Use [control-flow liveness](../decisions.md#only-the-analyzer-decides-a-move) to mark borrows, moves and copies. Cover sibling reads, partial moves, reinitialization, loop back edges, handlers and conditional results.
- Enforce [explicit copy](../../documentation/advanced/memory-management.md#explicit-copy) and unique ownership. Exercise [argument ownership](../decisions.md#who-owns-an-argument) through methods, generic calls and callbacks, plus borrowed and escaping captures.

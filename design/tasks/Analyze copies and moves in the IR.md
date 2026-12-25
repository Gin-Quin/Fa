---
status: done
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

## Result

The [ownership pass](../lowering.md#5-ownership) runs on the complete control flow and writes each transfer in the IR.

- **Liveness** · [Sibling reads](../../conformance/level-3/moves/sibling.fa), [partial moves](../../conformance/level-3/moves/partial.fa), [back edges](../../conformance/level-3/moves/back-edge.fa), [handlers](../../conformance/level-3/moves/handler.fa) and [conditional results](../../conformance/level-3/moves/conditional-error.fa).
- **Copies** · A structure used again needs [an explicit `copy`](../../conformance/level-3/moves/required.fa). A [unique value](../../conformance/level-3/destroy/nested-copy.foreign.fa) can only move.
- **Arguments** · [Generic methods](../../conformance/level-3/moves/generic-method.fa), [borrowed captures](../../conformance/level-3/moves/borrowed-capture.fa) and [saved captures](../../conformance/level-3/moves/saved-capture.fa).

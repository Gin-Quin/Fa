---
status: blocked
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-1, arrays, checker, lowering]
ids: ["20b"]
depends-on: ["[[Integrate array operations in the IR and engines]]", "[[Handle unproven array indices and get]]"]
---

# Check and lower array methods

Expose [array updates](../../documentation/collections/arrays.md#adding-and-removing-items) through the member lookup. Track the length after each change and discard invalid bounds.

## Acceptance

- Test `push`, `pop`, `insert`, `delete`, `take` and `clear`, including `insert` at the end, `pop` on an empty array and a failed operation leaving the contents unchanged.
- Check [capacity and reservation](../../documentation/collections/arrays.md#capacity-and-reservation). `reserve` requires a mutable receiver and evaluates its argument once even when the target ignores the hint.

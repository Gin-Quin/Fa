---
status: done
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

## Result

`4897af287` · `bcba59a0a`

The [checked operations](../checker.md#524-arrays) keep length facts on success and preserve the receiver on a failed index. Tests cover a write to an ancestor and a separate write to a sibling.

A change to the length of an array inside a union preserves the [selected alternative](../../conformance/level-1/arrays/optional-changes.fa).

`692c8a33d` · `e94862053`

A direct argument inside the receiver of a structural change gets `EF030`. [A copy or a disjoint field](../../conformance/level-1/arrays/copies-and-disjoint-arguments.fa) remains usable. [Optional receivers](../../conformance/level-1/field-facts/narrowed-receivers.fa) retain their presence after a change to the contents.

---
status: done
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-1, numbers, unions, narrowing]
ids: []
---

# Check integer literal types and disjoint ranges

## Acceptance

Check literal destinations, disjoint integer alternatives, partial range tests and the distinction between ordinary and wide representations. Reject overlapping ranges.

## Result

`a83801da4` · `a51b219e7` · `6aafc4532` · `6cac5d1b2`

A [literal type](../../conformance/level-1/integer-unions/) denotes a singleton interval. Disjoint intervals retain separate positions. Each representation of a mixed integer union has its own bounds and tests, including where both representations have a common value.

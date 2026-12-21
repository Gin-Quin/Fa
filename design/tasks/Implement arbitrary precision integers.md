---
status: done
priority: P3
milestone: alpha
area: Compiler
tags: [compiler, level-1, numbers, bigint, ir]
ids: []
depends-on: ["[[Decide when to support BigInt and Percentage]]"]
---

# Implement arbitrary precision integers

## Acceptance

- Test `12n`, a literal in a `BigInt` destination, conversion from a fixed integer and arithmetic beyond 128 bits.
- Exercise signed division and remainder, negative exponents, conversions back to fixed integers, ordering and text on both engines.

## Result

`d81e1d6c1` · `30d0d6730`

[Arbitrary precision arithmetic](../../conformance/level-1/big-integers/) uses exact integers across both engines. Wide flag sets retain their own operations in JavaScript.

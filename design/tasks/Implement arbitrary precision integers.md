---
status: todo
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

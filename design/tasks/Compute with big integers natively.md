---
status: blocked
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-4, native, numbers]
ids: []
depends-on:
  - "[[Compute with floats and percentages natively]]"
---

# Compute with big integers natively

Store a `BigInt` in a [counted block](../native-code.md#3-layouts) and run its operations in the runtime.

## Scope

- Constants, arithmetic, floor division, remainder and power
- Comparisons, hashing and printing
- `to_bigint`, `to_integer`, `to_float` and `parse_integer`
- `stop: out of memory` when a result cannot be held

---
status: backlog
priority: P3
milestone: alpha
area: Compiler
tags: [compiler, level-1, numbers, ir, javascript]
ids: ["25"]
---

# Support exact 64-bit and 128-bit integers

Implement `Int64`, `UInt64`, `Int128` and `UInt128` following [JavaScript compatibility](../../documentation/values/numbers.md#compatibility-with-javascript). Distinguish an explicit wide type from the default `Integer` on JavaScript.

## Acceptance

- Check minimum, maximum, overflow and text output for each type. Verify exact JavaScript `BigInt` output without a lossy number intermediate.
- Settle how a wide value enters `Integer` at and above 2⁵³. Cover a literal, a runtime value and an array item.

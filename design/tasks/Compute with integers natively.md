---
status: todo
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-4, native, numbers]
ids: []
---

# Compute with integers natively

Generate every integer operation of the [IR](../intermediate-representation.md#25-values) in [native code](../native-code.md).

## Scope

- The five [overflow policies](../intermediate-representation.md#33-stops): impossible, stop, wrap, saturate and none. `round` is JavaScript only and stays refused.
- Ranges beyond 64 bits, up to the exact result of two 128-bit operands
- `floor_divide`, `floor_remainder`, `power`, bits and shifts
- Enumerations and `Fields`: storage, tests, flag operations and names
- Printing of every width, enumeration and set of flags
- Unions that hold both an ordinary and a [wide integer](../../conformance/ir/level-1/wide-integers.ir)

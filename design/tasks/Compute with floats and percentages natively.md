---
status: blocked
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-4, native, numbers]
ids: []
depends-on:
  - "[[Compute with integers natively]]"
---

# Compute with floats and percentages natively

Generate the float and percentage operations of the [IR](../intermediate-representation.md#25-values) in [native code](../native-code.md), with the bits and the text that the interpreter gives.

The algorithms that LLVM has no instruction for move from the interpreter to a crate without the standard library, `fa-operations` (`packages/operations`). Both the [runtime](../native-code.md#7-the-runtime) and the interpreter call it.

## Scope

- Arithmetic, floor division, power, extrema, float functions and tests, on `Float64` and `Float32`
- Percentages and their scaling
- The shortest text of a float, of a `Float32` and of a percentage
- `to_float`, `to_integer`, `to_percentage` and `parse_float`

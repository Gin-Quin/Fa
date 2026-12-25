---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-4, native, arrays]
ids: []
---

# Store arrays and bytes natively

Store arrays and `Bytes` side by side in one [block](../native-code.md#3-layouts).

## Scope

- Creation, copy, move and release, also between two item types
- Index and view steps, for reading and for writing
- Every [array change](../../conformance/ir/level-1/array-mutations.ir), slices and sorting
- Equality and printing, after [the type functions](Compare%20and%20print%20every%20value%20natively.md)
- Bytes, UTF-8 encoding and decoding

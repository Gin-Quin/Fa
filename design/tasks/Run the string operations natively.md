---
status: blocked
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-4, native, strings]
ids: []
depends-on:
  - "[[Compare and print every value natively]]"
---

# Run the string operations natively

Run the string operations of the [IR](../intermediate-representation.md#25-values) on [text blocks](../native-code.md#text), with positions in UTF-16 code units.

The operations on characters move from the interpreter to `fa-operations`, which both engines call.

## Scope

- Length, units, code points and slices, with a direct path for ASCII
- Search, replacement, repetition and padding
- Case, whitespace, segmentation, split and join
- Lone surrogates cut from a pair and joined again

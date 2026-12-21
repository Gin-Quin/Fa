---
status: done
priority: P3
milestone: alpha
area: Compiler
tags: [compiler, level-1, numbers, methods, errors]
ids: []
---

# Complete built-in numeric operations

## Acceptance

- Cover the remaining level 1 numeric members including `abs`, `clamp`, `Math.min`, `Math.max` and integer parsing. Check the edge cases and evaluation order specified by the [number](../../documentation/values/numbers.md) and [arithmetic](../../documentation/operations/arithmetic.md) pages.
- Check integer overflow policies for wrapping, saturating and checked operations. Verify type errors and compare both engines.

## Result

`c53f92e0a` · `1c39eb07c` · `3a517466f` · `69b23d348` · `da355da89` · `16f6e269f` · `a672e9360` · `ab7a6dc32`

[Extrema](../../conformance/level-1/numbers/), [integer policies](../../conformance/level-1/integer-policies/), [parsing](../../conformance/level-1/parsing/) and [bit methods](../../conformance/level-1/integers/bit-operations-keep-the-receiver-width.fa) run together on both engines. The mixed program retains the interactions from the former `number-api.fa`. Each family also checks its own failure cases.

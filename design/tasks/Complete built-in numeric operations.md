---
status: todo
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

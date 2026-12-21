---
status: done
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-1, arrays, numbers, methods]
ids: []
---

# Order and sum arrays without callbacks

## Acceptance

Check numeric sums, stable natural order, reversal and in-place updates. Keep custom comparators and other callbacks with function values at level 2.

## Result

`a7c74d8a0` · `960ecc30c` · `6481d5f4d`

[Array operations](../../conformance/level-1/array-methods/) sum in the numeric base type under the selected overflow policy. Sorting and reversing can return a copy or mutate a writable place. The sort is stable, treats both zeros as equal and puts NaNs last. Strings use UTF-16 order. A custom comparator needs a function value at level 2.

---
status: done
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-1, arrays, strings, methods]
ids: []
---

# Construct and search arrays and strings

## Acceptance

Check `from`, including capacity options and argument order. Test direct search methods and optional positions on arrays and UTF-16 strings.

## Result

`6119dc4d0` · `d15960c97` · `66279ae7e` · `b66c77bb5` · `276adbeca` · `b5b189f3e`

The [constructors and searches](../checker.md#524-arrays) keep the evaluation order of written arguments. A missing position gives `none`. String positions count UTF-16 code units.

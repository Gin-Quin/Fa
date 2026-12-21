---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-0, checker, tests]
ids: []
---

# Check level 0 programs

## Result

[The checker](../checker.md#2-level-0) resolves names, checks types and issues diagnostics. It refuses later constructs with `E-LEVEL-1` and excessive nesting with `E-LIMIT-1`. Result in `66757f954`, with review fixes through `9acf9bf3d`.

[Case files](../../packages/checker/tests/cases/) cover recursion, shadowed prelude names, unreachable jumps, nested expressions and cascading diagnostics. The robustness test checks both targets for panics on legacy inputs.

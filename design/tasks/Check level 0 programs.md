---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, checker, tests]
---

# Check level 0 programs

Create `fa-checker` for [level 0](../compiler-architecture.md#language-levels): names, types and diagnostics.

A construct of a later level gets `E-LEVEL-1`. Each rule has an accepted program and a refused one.

## Result

`fa-checker` gives the [checked program](../checker.md) of level 0 and its diagnostics. A rule is a case file of `packages/checker/tests/cases/<area>/`; the conformance programs of level 0 are checked the same way, and no program of `conformance/legacy/` makes the checker panic on either target.

A review by another model found defects in the first version (recursion without a written result, prelude names, dead `break`, groups, cascades of diagnostics, stack overflows on deep code). The second version fixes them with one case per defect, and code that nests deeper than `MAXIMUM_DEPTH` gets `E-LIMIT-1`.

---
status: done
priority: P3
milestone: alpha
area: Compiler
tags: [compiler, level-1, numbers, design]
ids: ["27"]
---

# Decide when to support BigInt and Percentage

Decide separately where [arbitrary precision integers](../../documentation/values/numbers.md#big-integers) and [percentages](../../documentation/values/numbers.md#percentages) enter the rebuild. The JavaScript representation of wide integers does not settle the Fa `BigInt` API.

## Acceptance

- For each type, record the target level and the first examples of literals, conversions and arithmetic.
- Link the implementation tasks from the chosen level. Keep the corresponding refusals until the examples run on both engines.

## Result

`307cc5e55`

Both types enter at level 1. [BigInt](Implement%20arbitrary%20precision%20integers.md) preserves integer precision. [Percentage](Implement%20percentages.md) carries a binary64 fraction with distinct arithmetic rules. The [scope](../checker.md#scope-of-level-1) includes the first examples.

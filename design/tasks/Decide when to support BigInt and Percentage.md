---
status: backlog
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

---
status: backlog
priority: P3
milestone: alpha
area: Compiler
tags: [compiler, level-1, ranges, types]
ids: ["21"]
---

# Support Range values

Represent [a stored range](../../documentation/values/ranges.md#ranges-as-values) with the existing record operations. Keep literal range loops and patterns working.

## Acceptance

- Construct, pass, return and update `start`, `end` and `includesEnd`. Check an absent endpoint and both upper bound conventions.
- Compare a stored range with its literal in iteration. Reject iteration without a start and avoid incrementing past the last included integer.

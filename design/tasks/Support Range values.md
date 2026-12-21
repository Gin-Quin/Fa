---
status: done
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

## Result

`9146afd0b` · `78ec08451` · `075a3e3d4`

Open and closed intervals use a structural record. [Stored loops](../../conformance/level-1/ranges/iterate.fa) test the last inclusive item before advancing. A missing start is diagnosed statically when known and stops the loop at entry otherwise.

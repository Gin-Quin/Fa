---
status: done
priority: P3
milestone: alpha
area: Checker
tags: [checker, level-1, ranges, types, design]
ids: []
---

# Decide the scope of is in

Decide when to admit membership for a [stored range](../../documentation/values/ranges.md#matching-a-range), a flag set and collections. Literal range patterns already work with `is`.

## Acceptance

- Record the level of each receiver family and the corresponding tests or later-level diagnostics.
- Distinguish `score is in passing` from `score is 0..60` and the warning for `score is in 0..60`.

## Result

`307cc5e55`

[Receiver families](../checker.md#scope-of-level-1) determine the level. Ranges, flags and [array membership](Check%20membership%20in%20arrays.md) belong to level 1.

The operator of a range written in place [changed on 2026-12-31](Require%20is%20in%20and%20is%20not%20in%20for%20range%20tests.md): it is `is in`, as for a stored range.

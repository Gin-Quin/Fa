---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-2, collections, ir, interpreter, javascript]
ids: []
---

# Implement maps and sets

## Acceptance

Test insertion, repeated keys, membership, access, iteration, updates, copies, set operations and stable variants. Keep key equality consistent across targets, including NaN and composite keys.

## Result

`8109dad61` · `240dc5330` · `f5d222d6c` · `019a40646` · `e7e13a451` · `e4e025c22`

[Tables](../../conformance/level-2/tables/) exercise ordinary and growing storage, copies, iteration, set algebra, repeated keys and missing reads. [Structural keys](../../conformance/level-2/tables/structural-keys.fa) cover nested values, signed zero and NaN. Both engines consume the same table operations.

---
status: done
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-1, arrays, collections]
ids: []
---

# Implement growing arrays

## Acceptance

Preserve the storage choice through literals, constructors, joins, reads and writes. Allow append and reject operations that move or remove an existing item. Leave reference lifetimes to level 3.

## Result

`0c0f669ce`

[Growing arrays](../../conformance/level-1/growing-arrays/) preserve the active items across appends, copies, assignments and iteration. `CL040` rules out operations that could invalidate positions. The engines share array storage until references make the physical location observable.

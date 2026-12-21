---
status: done
priority: P3
milestone: alpha
area: Checker
tags: [checker, level-1, loops, optionals, lowering]
ids: ["20b"]
---

# Loop over optional values with while let

Check [the optional loop binding](../../documentation/control-flow/loops.md#looping-over-an-optional-value) with a fresh name scoped to each iteration. A function returning an optional can exercise this independently of array methods.

## Acceptance

- Evaluate the condition before each iteration, including after `continue`. Narrow the bound name and stop at `none`.
- Refuse a non-optional source. Exercise the documented `stack.pop()` example when array methods are available.

## Result

`d29c3d5d5` · `4897af287`

The [stack example](../../conformance/level-1/loops/while-let-pop.fa) evaluates the condition again after each round. A stored `none` also stops the loop.

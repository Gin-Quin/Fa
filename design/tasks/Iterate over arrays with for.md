---
status: done
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-1, arrays, loops, lowering]
ids: ["19"]
depends-on: ["[[Integrate array writes]]"]
---

# Iterate over arrays with for

Lower [array iteration](../../documentation/collections/arrays.md#iteration) to an index loop with a proven access. Cover the element alone and the element with its index.

## Acceptance

- Test an empty array, `break`, `continue` and an expression that constructs the receiver once.
- A write through the loop variable updates the mutable source. Refuse writes through an immutable source. Check structural changes during iteration when mutation methods are available.

## Result

`b0afbed67` · `4897af287`

A mutable loop binding denotes its source item. The checker protects the source and its ancestors against structural changes during iteration, including through nested bindings.

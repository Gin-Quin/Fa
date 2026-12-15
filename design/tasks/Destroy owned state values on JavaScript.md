---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, javascript, reactivity, resources, tests]
---

# Destroy owned state values on JavaScript

A [module state array](../reviews/repros/alpha-state/drop-state.foreign.fa) owns two tickets. On `0d4542476`, Bun and Node print only `result 2`. Native O0 and O3 also print `drop 40` and `drop 80`, in that order. Changing just the declaration to [mutable](../reviews/repros/alpha-state/drop-mutable.foreign.fa) restores both lines on JavaScript. No watch, mutation or task is involved.

Check [a single local resource](../reviews/repros/alpha-state/local.foreign.fa) and [a local array](../reviews/repros/alpha-state/local-array.foreign.fa). In the first example, both JavaScript engines omit `drop 40` after `result 40`. In the second, both omit the same two lines as at module scope. At both scopes the same problem affects records, tuples, optionals and growing arrays. The corresponding `mutable` declarations already release their values.

Apply [normal destruction](../../documentation/advanced/memory-management.md#lifetimes-and-destruction) to the current value when its last owner goes away. Check replacement, early exits and a nonescaping borrow that ends before the ticket is destroyed. An escaping closure capturing the unique ticket must still be refused with `MEM003`. Do not destroy moved values twice. Preserve the [module order](Flush%20synchronous%20JavaScript%20watches%20before%20dropping%20module%20values.md) relative to watches.

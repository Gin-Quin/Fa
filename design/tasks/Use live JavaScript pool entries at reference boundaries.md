---
status: todo
priority: P2
milestone: alpha
area: JavaScript
tags: [javascript, collections, calls, references, tests]
---

# Use live JavaScript pool entries at reference boundaries

[Pass an integer loop item as a dependent argument](../reviews/repros/alpha-replacement/loop-dependent.fa) and [return it by reference](../reviews/repros/alpha-replacement/loop-forward.fa). Both package checks on `723e1a46f` accept these programs. JavaScript builds reject the argument and return with `AN001`. Native O0 and O3 print 2 and 4 in the first case and increment exactly one of the stored values in the second.

A loop variable can require the stored element's location even when its body does not assign to the variable. Use the same slot that an explicit intermediate `use` binding selects. Check both direct boundaries, an intervening binding, repeated equal entries and a gap in the pool. Preserve [stable references](../../documentation/collections/pools.md#stable-references) across growth and leave iteration order unspecified.

These scalar cases are distinct from [structured value-pool arguments](Support%20structured%20value-pool%20reference%20arguments%20on%20JavaScript.md).

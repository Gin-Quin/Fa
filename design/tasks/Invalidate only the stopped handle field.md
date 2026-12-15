---
status: todo
priority: P2
milestone: alpha
area: Ownership
tags: [ownership, tasks, concurrency, workers, checks]
---

# Invalidate only the stopped handle field

[Shut down one pool and submit to its sibling](../reviews/repros/alpha-workers/ownership/after-sibling.fa). With no borrower pending, the standalone checker on `5fff5e1ba` refuses the second operation with `MEM002`. The same refusal occurs when stopping the second pool and when assigning a new pool to the first field. Without the first shutdown, the program prints 42 on Bun, Node and native at both levels.

Follow [partial field moves](../../documentation/advanced/memory-management.md#partial-field-moves) when a handle is consumed. Invalidate the affected field and its aliases. Keep same-field and whole-owner reads invalid until restoration on every path. Preserve sibling reads and allow a fresh assignment to restore the path. Check worker stop, pool shutdown and other resolved operations ending a unique lifetime. Remove the current refusal marker once this reproduction passes.

---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, tasks, concurrency, javascript, native, workers]
depends-on: ["[[Check loans leaving started blocks]]"]
---

# Transfer named task results out of started blocks

[The parent block](../reviews/repros/alpha-workers/started/handoff.fa) binds `let out = start read(gate)` and returns `out`. The caller takes the child, sends 42 and waits for it. On `5fff5e1ba` and `3153a5fa9`, Bun and Node print −1 and native prints 0 at both levels. Returning `start read(gate)` directly or returning the named task through an ordinary started function prints 42 everywhere.

The same shape [returning a named pool job](../reviews/repros/alpha-workers/started/pool-handoff.fa) causes native to stop with 101. Returning the submit expression directly succeeds on native. [JavaScript loses even the direct pool result](Return%20JavaScript%20pool%20jobs%20from%20started%20tasks.md).

Transfer a [unique task](../../documentation/advanced/memory-management.md) to the result exactly once before local cleanup. Check pending and ready children, success, failure, cancellation, more than one local and an unused result. Preserve destruction of other locals and cancellation of children that remain owned by the ending scope.

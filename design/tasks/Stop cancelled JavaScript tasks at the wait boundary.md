---
status: todo
priority: P1
milestone: alpha
area: Tasks
tags: [javascript, tasks, concurrency, cancellation]
---

# Stop cancelled JavaScript tasks at the wait boundary

[Cancellation](../../documentation/advanced/concurrency.md#cancelling-a-task) can be requested while a task is running. It takes effect at the next suspension or exit. A [running owner](../reviews/repros/alpha-collection/running-transfer.fa) must still be able to transfer a live task before then. Preserve `waiting true` after that transfer.

On `1a904fba1`, Bun misses the operand of the next wait both when [the child is waiting](../reviews/repros/alpha-collection/running-wait.fa) and when [the child has just started](../reviews/repros/alpha-collection/after-cancel.fa). Expect `waiting false` and no child output, as on native. Cancel a pending operation before it can enter a wait queue. A task whose wait has resolved remains suspended until it actually resumes. A cancellation in this interval must prevent user code from resuming. Preserve ready operations, consumed results and the lifetimes of running borrowers.

---
status: todo
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, javascript, concurrency, cancellation]
---

# Check cancellation before registering JavaScript waits

On `1a904fba1`, Bun misses the operand of the next wait both when [the child is waiting](../reviews/repros/alpha-collection/running-wait.fa) and when [the child has just started](../reviews/repros/alpha-collection/after-cancel.fa). Expect `waiting false` and no child output, as on native.

On `e01187949` Bun and Node still print `waiting true` in both cases. The second also prints `child started`. The operand of the wait has left its collection. If the current task is already cancelled, release the operand before subscribing to it or yielding, even when it has no parent. Preserve the [transfer before suspension](../reviews/repros/alpha-collection/running-transfer.fa).

A [cancelled task about to wait for an item](../reviews/repros/alpha-channels/rendezvous/cancel-receive.fa) must leave 42 for the live receiver. Bun and Node print `true`, `none`, `cancelled`. Native O0 and O3 print `true`, 42, `cancelled`. Preload 7 before starting the task. All four builds print `reader 7` and `resumed` first, then `true`, 42 and `cancelled`.

Check [cancellation](../../documentation/advanced/concurrency.md#cancelling-a-task) where an operation would actually wait. Preserve immediate transfers, errors and free locks. Cover contended locks, timers, retries on shared handles and the yield budget. Apply the same rule to [sends with an owned input](Destroy%20undelivered%20channel%20items%20on%20JavaScript.md) when withdrawal can dispose of that input.

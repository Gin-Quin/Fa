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

Check resources acquired during a wait too. Cancel after a successful lock but before a budget yield resumes, or after a channel delivers a task before the receiver resumes. The wait still owns the undelivered value. It must release the guard or cancel the payload once. Test a successful handoff and a result already taken by its owner. Distinguish cancellation at this boundary from [discarding a completed result](Release%20unclaimed%20mutex%20guards%20returned%20by%20JavaScript%20tasks.md).

[Deliver a child task, then cancel its receiver before it resumes](../reviews/repros/alpha-collection/received-task.fa). The receiver is suspended and the synchronous send succeeds. Cancelling the receiver must drop the pending result and cancel the child, leaving 42 available on the gate. On `5fff5e1ba`, Bun and Node print `true` and `none`. Native prints `true` and 42 at both levels. Without cancellation, await the receiver instead of inspecting the gate. The receiver prints 42 on all four builds. The sender must not destroy an item after successful delivery.

A [running sender that cancels itself](../reviews/repros/alpha-channels/rendezvous/cancel-before-send.fa) cannot begin a blocking send. Its live successor must supply 2, complete with `true` and leave the first task cancelled. Without a successor expect `none`. Test with a full capacity-one buffer too, draining the existing item first. On `632e147bf` both JS engines admit the cancelled sender into the full queue. Preserve an immediate handoff to a waiting receiver and an immediate write to free space.

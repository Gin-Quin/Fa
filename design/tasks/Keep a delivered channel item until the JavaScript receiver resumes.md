---
status: blocked
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, javascript, channels, cancellation, ownership]
depends-on:
  - "[[Stop cancelled JavaScript tasks at the wait boundary]]"
  - "[[Drop JavaScript record tasks in the required order]]"
---

# Keep a delivered channel item until the JavaScript receiver resumes

[Deliver a child task, then cancel its receiver before it resumes](../reviews/repros/alpha-collection/received-task.fa). The receiver is suspended and the synchronous send succeeds. Cancelling the receiver must drop the pending result and cancel the child, leaving 42 available on the gate. On `5fff5e1ba`, Bun and Node print `true` and `none`. Native prints `true` and 42 at both levels. Without cancellation, await the receiver instead of inspecting the gate. The receiver prints 42 on all four builds. The sender must not destroy an item after successful delivery.

A successful delivery moves ownership from the sender to the receive operation before its notification. The operation must dispose of the item exactly once if the reader stops before taking it. On a yield before consumption, retry against the current channel. Cover competing readers, optional values and a sender cancelled after success. Preserve the guard case at the [wait boundary](Stop%20cancelled%20JavaScript%20tasks%20at%20the%20wait%20boundary.md).

On `8cf0cddbc`, receive an owned child task with the cooperative budget exhausted. Cancel the receiver during the resulting yield. The task can finish without ever reaching a receiver, and its result 42 is lost. Test cancellation on each side of the yield. The task must remain available until taken or be disposed of once by its current owner.

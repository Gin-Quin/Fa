---
status: blocked
priority: P1
milestone: alpha
area: Tasks
depends-on: ["[[Release guards held in JavaScript aggregates]]"]
tags: [tasks, ownership, javascript, concurrency, cancellation]
---

# Release unclaimed mutex guards returned by JavaScript tasks

[Cancel a completed task that returned a guard](../reviews/repros/alpha-workers/started/unclaimed-cancel.fa), then lock the same mutex. On `5fff5e1ba` Bun and Node stop with code 101 at the second lock. Native prints 42 at both optimization levels. Dropping the task at block exit without cancellation has the same result. Taking the guard and letting its scope end prints 42 twice on all builds.

[The task owns its completed result](../../documentation/advanced/concurrency.md#tasks) until it is taken or discarded. Dispose of an unclaimed guard exactly once. Check cancellation, ordinary destruction, detached completion, explicit transfer and a waiter already queued. Keep the lock held while a real owner still exists. This also fails without a worker, a timer or a pending lock.

[Discard a completed task's pair](../reviews/repros/alpha-guards/held-pair-cancel.fa). On `0d4542476`, Bun and Node stop at the second lock with code 101. Native O0 and O3 print 42. In a detached block, the child itself discards the last expression. A discarded pair fails there, while a discarded bare guard succeeds. These are [ordinary aggregate cleanup controls](Release%20guards%20held%20in%20JavaScript%20aggregates.md).

[Detach a call that returns the guard](../reviews/repros/alpha-guards/returned-detach.fa) to exercise cleanup of a completed result. On `8cf0cddbc` Bun, Node and web in both output formats stop at the second lock with code 101. Native O0 and O3 print 42. A returned pair or record containing the guard fails the same way. Keep the explicit take as a control. Taking the bare guard and ending its scope prints 42 twice in all eight tested runs. Use the same typed cleanup for unclaimed results as for ordinary aggregates.

Check completed results separately from cancellation while waiting. At `8cf0cddbc` a direct guard in a completed result still blocks the next acquisition after dropping or cancelling the task. Exercise an already detached result and a taken result as controls. Repeat with a tuple or a record, a sibling guard and a shared handle. Require one destruction by the last owner and no second destruction after a take.

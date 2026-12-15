---
status: todo
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, ownership, javascript, concurrency, cancellation]
---

# Release unclaimed mutex guards returned by JavaScript tasks

[Cancel a completed task that returned a guard](../reviews/repros/alpha-workers/started/unclaimed-cancel.fa), then lock the same mutex. On `5fff5e1ba` Bun and Node stop with code 101 at the second lock. Native prints 42 at both optimization levels. Dropping the task at block exit without cancellation has the same result. Taking the guard and letting its scope end prints 42 twice on all builds.

[The task owns its completed result](../../documentation/advanced/concurrency.md#tasks) until it is taken or discarded. Dispose of an unclaimed guard exactly once. Check cancellation, ordinary destruction, detached completion, explicit transfer and a waiter already queued. Keep the lock held while a real owner still exists. This also fails without a worker, a timer or a pending lock.

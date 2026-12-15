---
status: todo
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, javascript, workers, cancellation, ownership, concurrency]
---

# Release shared guards when a JavaScript pool job expires

[Warm a pool and await a signal](../reviews/repros/alpha-workers/expired/main.fa) from [a worker holding the mutex](../reviews/repros/alpha-workers/expired/Locker.worker.fa). The method writes 42 under the guard, signals and waits for 500 ms. The pool has a 200 ms timeout. On `5fff5e1ba`, Bun and Node both print 1, 1 and `timeout`, then stop with code 101 on the next lock. Ordinary cancellation and waiting for the worker succeed. Warming reduces the startup delay. The second 1, received from the worker after it writes 42, proves the guard was acquired.

Preserve [guard cleanup](../../documentation/advanced/memory-management.md) and progress when the result expires. Deliver the timeout once. The replacement must start with fresh state. Do not lose an acquired guard, unlock a live owner's critical section or let late completion affect a new owner. Cover queued waiters, cancellation during a wait and holders in nested calls. Keep the [native wake source](Keep%20native%20worker%20wake%20sources%20through%20cancellation.md) case as a control.

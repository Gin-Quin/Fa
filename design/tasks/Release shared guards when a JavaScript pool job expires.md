---
status: blocked
priority: P1
milestone: alpha
area: Tasks
depends-on: ["[[End started JavaScript worker calls on a cancelled answer]]"]
tags: [tasks, javascript, workers, cancellation, ownership, concurrency]
---

# Release shared guards when a JavaScript pool job expires

[Warm a pool and await a signal](../reviews/repros/alpha-workers/expired/main.fa) from [a worker holding the mutex](../reviews/repros/alpha-workers/expired/Locker.worker.fa). The method writes 42 under the guard, signals and waits for 500 ms. The pool has a 200 ms timeout. On `5fff5e1ba`, Bun and Node both print 1, 1 and `timeout`, then stop with code 101 on the next lock. Ordinary cancellation and waiting for the worker succeed. Warming reduces the startup delay. The second 1, received from the worker after it writes 42, proves the guard was acquired.

Preserve [guard cleanup](../../documentation/advanced/memory-management.md) and progress when the result expires. Deliver the timeout once. The replacement must start with fresh state. Do not lose an acquired guard, unlock a live owner's critical section or let late completion affect a new owner. Cover queued waiters, cancellation during a wait and holders in nested calls. Keep the [native wake source](Keep%20native%20worker%20wake%20sources%20through%20cancellation.md) case as a control.

Use the same synchronized example with `job.cancel()` in place of awaiting the timeout. On `c823d22e8` Bun and Node print 1, 1 and 43. The method is still holding the guard when interest in its result ends. Extending timeout enforcement to this path can strand the guard and stop the caller with code 101. Check [worker availability after cancellation](Wait%20for%20a%20cancelled%20JavaScript%20pool%20call%20to%20release%20its%20worker.md) and verify that the next owner can acquire the mutex after the last operation of the previous owner. Retain the timed and untimed controls.

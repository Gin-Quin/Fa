---
status: blocked
priority: P1
milestone: alpha
area: Tasks
depends-on: ["[[Unlink a cancelled native wake exactly once]]", "[[Retire a timed out native pool slot before replacing it]]", "[[Release native executors created inside worker threads]]"]
tags: [native, tasks, concurrency, cancellation, workers]
---

# Keep native worker wake sources through cancellation

In [a direct worker](../reviews/repros/alpha-workers/locker/cancel.fa), [a pool](../reviews/repros/alpha-workers/locker/pool.fa) and [a timed-out job](../reviews/repros/alpha-workers/locker/timeout.fa), the worker signals while holding a mutex. The main task cancels or times out the result and waits for the mutex. On `1a904fba1` and `162c9a474` at both optimization levels, the executor stops with code 101 even though the worker can still release the lock. Without cancellation or with an explicit worker join, the lock becomes available and the program prints `43`.

The lifetime of a possible wake is distinct from the lifetime of the returned result. Retain the former until the worker can no longer wake a shared waiter. Preserve timeout behavior, shutdown of detached work, genuine deadlock detection and progress with idle workers.

Check cancellation while blocked, activity on unrelated shared objects, final cleanup after a silent worker and prompt exit when only abandoned work remains. An abandoned worker blocked on a condition cannot by itself keep a deadlocked program alive.

[A nested worker](../reviews/repros/alpha-workers/nested/cancel.fa) can still affect the caller after cancellation. Let a parent submit to a child pool, then wait on a gate. The child signals that it started, prints no output itself, sends 43 on the caller's channel and opens the gate. The caller cancels its task after the signal and must still receive 43. At both native optimization levels the executor can report 101 while the child can still send. Conversely, if the only child is itself waiting on a permanently empty channel and the cancelled parent waits for that child, preserve the genuine deadlock diagnostic at the caller's receive. Cover both directions before changing activity accounting.

The same distinction applies to parallel loops. Have two iterations signal the caller, which cancels the parent after receiving both signals. With one remaining sender, expect 43. With both iterations waiting on an empty channel, expect 101 at the caller's receive. Cover a parent waiting for shutdown, a job queued behind blocked workers, dispatch before the first turn and the last helper returning to a parent that sends. Count possible progress across the whole chain, including wakeups in flight, independently of whether a caller still wants the answer. Preserve prompt termination when no work remains.

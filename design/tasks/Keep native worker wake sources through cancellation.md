---
status: todo
priority: P1
milestone: alpha
area: Tasks
tags: [native, tasks, concurrency, cancellation, workers]
---

# Keep native worker wake sources through cancellation

In [a direct worker](../reviews/repros/alpha-workers/locker/cancel.fa), [a pool](../reviews/repros/alpha-workers/locker/pool.fa) and [a timed-out job](../reviews/repros/alpha-workers/locker/timeout.fa), the worker signals while holding a mutex. The main task cancels or times out the result and waits for the mutex. On `1a904fba1` and `162c9a474` at both optimization levels, the executor stops with code 101 even though the worker can still release the lock. Without cancellation or with an explicit worker join, the lock becomes available and the program prints `43`.

The lifetime of a possible wake is distinct from the lifetime of the returned result. Retain the former until the worker can no longer wake a shared waiter. Preserve timeout behavior, shutdown of detached work, genuine deadlock detection and progress with idle workers.

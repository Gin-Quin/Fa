---
status: todo
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, workers, concurrency, tasks, cancellation]
---

# Keep local waiters when a JavaScript handle becomes shared

In [the mutex example](../reviews/repros/alpha-workers/waiter/application/main.fa) a local task is already waiting when the mutex first reaches a [worker](../reviews/repros/alpha-workers/waiter/application/Reader.worker.fa). Native prints `waiting`, `false`, `42`, `released`, `42`. At `1a904fba1` both Bun and Node stop after `waiting` because the message contains local callbacks.

Keep the local wait queue functional when the handle is promoted. Only shared storage and the information needed to reconstruct the handle should cross the worker boundary. Check contended acquisition, existing channel senders and receivers, cancellation and repeated sends. Every live waiter must make progress exactly once.

Protecting the message from local callbacks makes the clone succeed. Without preserving local waiters the program then stops after `released` with code 101 on both Bun and Node. Test that the final local acquisition still reads 42 after promotion.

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

A [sender blocked on a full channel](../reviews/repros/alpha-workers/channel/application/main.fa) must remain pending when a [worker closes the channel](../reviews/repros/alpha-workers/channel/application/Reader.worker.fa). On `1a904fba1` and `75a36c90f`, Bun and Node print `true`, `sent`, `1 2`. Native prints `true`, `closed`, `1 none`. Promotion must not enqueue the second value without room or lose the sender's pending close failure.

[Hand the mutex to the first of two waiting tasks](../reviews/repros/alpha-collection/lock-promotion/application/main.fa), then [send it to a worker](../reviews/repros/alpha-collection/lock-promotion/application/Reader.worker.fa) and cancel the first task before it takes the guard. On `3fdd2a9fe` both JavaScript engines and native preserve the second waiter. The trial at `37275d574` loses it and deadlocks on Bun and Node. Require no intervening acquisition by the caller, a single `taken 2 42`, then `later 42` and `worker 7`. Check cancellation before promotion and after it.

Unlock transfers an existing grant to the oldest local waiter before making the shared word available. Test ordinary release and [withdrawal of a granted wait](Stop%20cancelled%20JavaScript%20tasks%20at%20the%20wait%20boundary.md) before and after the change of backing. Other wrappers must observe uninterrupted exclusion until the local queue drains, then see the last write. Check channel promotion separately before closing this action.

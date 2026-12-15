---
status: todo
priority: P1
milestone: alpha
area: Tasks
depends-on: ["[[Keep native worker wake sources through cancellation]]"]
tags: [tasks, native, concurrency, workers, cancellation]
---

# Expire late native worker results when the caller is busy

[A warmed pool](../reviews/repros/alpha-workers/deadline/application/main.fa) runs a [short and a long job](../reviews/repros/alpha-workers/deadline/application/Clock.worker.fa), with and without a busy caller. A shared counter signals the beginning and end of work. The budget is 200 ms. Each short job must return 1 and leave the count at 1. Both 320 ms jobs must [time out and restart](../../documentation/advanced/concurrency.md#3-worker-pools), observed as `-1` and a fresh count of 0.

At `1a904fba1` the last job returns 1 and the next call sees 1. The caller cannot dispatch the timer for 500 ms. A completion posted after the deadline can win before that timer is handled. The same symptom occurred under Valgrind in [the worker pool fixture](../../packages/codegen-llvm/tests/programs/async-worker-pool.fa) at -O0.

Determine the outcome from the job's execution interval. Discard a late result exactly once, preserve fresh state for the next job, and keep an on-time result even if the caller is busy. Check immediate queue reuse, shutdown, cancellation and pending shared waiters. Exercise completion on both sides of the deadline with deterministic synchronization. [The inverse JavaScript case](Keep%20timely%20JavaScript%20worker%20results%20when%20the%20caller%20is%20busy.md) uses the same program.

Ensure replacement can make progress even while the submitter is blocked on a full queue or waiting for shutdown. Start the budget at actual execution. A completion on time must survive delay acquiring the pool lock. An expired worker must never dequeue a successor.

A single local caller can also block its own timer during shutdown. Have a pool worker wait on an empty channel with a 500 ms timeout. Immediately after admission call `shutdown()` before awaiting the result. On `5fff5e1ba` both native builds hang instead of reporting the timeout. The caller must be able to await the timeout after shutdown, release the expired body and run a subsequent worker normally. This differs from [retirement when a timer has already fired](Retire%20a%20timed%20out%20native%20pool%20slot%20before%20replacing%20it.md).

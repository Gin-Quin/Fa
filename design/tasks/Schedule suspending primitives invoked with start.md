---
status: todo
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, concurrency, calls, native, javascript, channels, workers]
depends-on: ["[[Return JavaScript pool jobs from started tasks]]"]
---

# Schedule suspending primitives invoked with start

[Starting a receive](../reviews/repros/alpha-workers/started/receive.fa) must let the caller send the value. [Starting a send](../reviews/repros/alpha-workers/started/send.fa) on a full channel must let the caller make room. On `5fff5e1ba`, Bun, Node and native at both levels all stop with code 101 before printing `release`. A started function that awaits the operation prints `release` then 42 for the receive, or 3 and 42 for the send. Even [an available lock](../reviews/repros/alpha-workers/started/lock.fa) stops with 101 on Bun and Node. Native successfully prints 42 after `release`.

[Starting a pool submission](../reviews/repros/alpha-workers/started/pool.fa) with a [busy worker](../reviews/repros/alpha-workers/started/Member.worker.fa) and a full queue is accepted in both pipelines. At both `5fff5e1ba` and `3153a5fa9`, native blocks before the caller can release the worker. JavaScript generates an invalid `await` in a synchronous wrapper even with an empty queue. The expected output is `release`, 42, `ok`, `ok`. With `let pending = start sleep(250)` the first statement after creation already runs about 250 ms late on native. Bun and Node allow it to run before the sleep finishes.

Apply the [start rule](../../documentation/advanced/concurrency.md#tasks) across the suspending built-ins. Bind receiver, arguments and defaults once, in source order. The started operation may wait without blocking its caller. Check ready and pending operations, errors, detached and kept starts, cancellation on either side of registration, task results and ownership. Preserve the existing checks on blocking calls and the behavior of direct awaits. See also [returning a job](Return%20JavaScript%20pool%20jobs%20from%20started%20tasks.md).

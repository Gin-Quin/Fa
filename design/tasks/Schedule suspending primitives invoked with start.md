---
status: todo
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, concurrency, calls, native, javascript, channels, workers]
depends-on: ["[[Return JavaScript pool jobs from started tasks]]", "[[Prevent pool shutdown while a submitter still needs it]]", "[[Keep native channels alive while an operation waits]]", "[[Keep the selected native mutex alive across a reactive flush]]"]
---

# Schedule suspending primitives invoked with start

[Starting a receive](../reviews/repros/alpha-workers/started/receive.fa) must let the caller send the value. [Starting a send](../reviews/repros/alpha-workers/started/send.fa) on a full channel must let the caller make room. On `5fff5e1ba`, Bun, Node and native at both levels all stop with code 101 before printing `release`. A started function that awaits the operation prints `release` then 42 for the receive, or 3 and 42 for the send. Even [an available lock](../reviews/repros/alpha-workers/started/lock.fa) stops with 101 on Bun and Node. Native successfully prints 42 after `release`.

[Starting a pool submission](../reviews/repros/alpha-workers/started/pool.fa) with a [busy worker](../reviews/repros/alpha-workers/started/Member.worker.fa) and a full queue is accepted in both pipelines. At both `5fff5e1ba` and `3153a5fa9`, native blocks before the caller can release the worker. JavaScript generates an invalid `await` in a synchronous wrapper even with an empty queue. The expected output is `release`, 42, `ok`, `ok`. With `let pending = start sleep(250)` the first statement after creation already runs about 250 ms late on native. Bun and Node allow it to run before the sleep finishes.

Apply the [start rule](../../documentation/advanced/concurrency.md#tasks) across the suspending built-ins. Bind receiver, arguments and defaults once, in source order. The started operation may wait without blocking its caller. Check ready and pending operations, errors, detached and kept starts, cancellation on either side of registration, task results and ownership. Preserve the existing checks on blocking calls and the behavior of direct awaits. See also [returning a job](Return%20JavaScript%20pool%20jobs%20from%20started%20tasks.md).

A delayed call must have a valid receiver from creation through admission. With a named work function, retain `CONC018` on [escape](../reviews/repros/alpha-workers/started/start-escape.fa) and `REF013` on [replacement](../reviews/repros/alpha-workers/started/start-receiver.fa) or overlapping shutdown once the receiver and shutdown checks land. Allow shutdown after both awaits.

Before signing off, exercise [withdrawal from a full pool](Pass%20available%20JavaScript%20pool%20capacity%20to%20the%20next%20live%20submitter.md), [unclaimed guard disposal](Release%20unclaimed%20mutex%20guards%20returned%20by%20JavaScript%20tasks.md) and [cancellation across a wait](Stop%20cancelled%20JavaScript%20tasks%20at%20the%20wait%20boundary.md) through the started operations. Keep those responsibilities in the shared wait and cleanup paths.

---
status: blocked
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, javascript, workers, concurrency, tests]
depends-on: ["[[Drain queued jobs when a JavaScript worker pool shuts down]]"]
---

# Wait for admitted JavaScript pool work before shutdown returns

[Release a single busy worker](../reviews/repros/alpha-workers/drain/finish.fa), shut down its pool and read the shared counter before awaiting the result. The [worker](../reviews/repros/alpha-workers/drain/Member.worker.fa) and its caller bring the counter to 2. The submitted function increments it to 3 after its method returns. No other job is waiting. On `8cf0cddbc` Bun and Node print 2 then 1. Both native builds print 3 then 1. Moving the await before shutdown gives 3 then 1 everywhere.

[Shutdown waits for the calls](../../documentation/advanced/concurrency.md#3-worker-pools). Require 3 then 1 even when a synchronous helper calls `pool.shutdown()`. Check a final effect in the method too, and check errors, several workers, cancellation, timeout, empty pools and destruction. Preserve final results for a later await. Keep work on unrelated pools independent.

[Draining queued jobs](Drain%20queued%20jobs%20when%20a%20JavaScript%20worker%20pool%20shuts%20down.md) covers the jobs the pool must retain. An eventual result alone cannot show whether shutdown returned too early.

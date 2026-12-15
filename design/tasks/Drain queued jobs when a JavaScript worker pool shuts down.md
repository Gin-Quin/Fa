---
status: blocked
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, javascript, concurrency, workers, cancellation]
---

# Drain queued jobs when a JavaScript worker pool shuts down

[Hold the only worker](../reviews/repros/alpha-workers/drain/Member.worker.fa) until [two more jobs are queued](../reviews/repros/alpha-workers/drain/main.fa). Release the worker and shut down the pool. Every submitter has returned its job. On `1a904fba1` the standalone check succeeds. Native prints 1, 2 and 3 at both optimization levels. Bun and Node print 1 and stop with code 101 while awaiting the second job. Cancelling just that job before releasing the worker leaves the third stuck as well. Native then prints 1 and 2. Waiting for all the results before shutdown succeeds everywhere.

[Shutdown](../../documentation/advanced/concurrency.md#3-worker-pools) waits for admitted work, including queued jobs. Dispatch jobs in queue order. Each live job must finish once. Jobs cancelled while queued must never run or strand their neighbors. [An already running method](Wait%20for%20a%20cancelled%20JavaScript%20pool%20call%20to%20release%20its%20worker.md) can still have effects and occupies its worker until it finishes. Preserve the results or errors for later awaits. Stop workers once they finish. Check a single active job, several workers, idle pools, cancellation, failures, explicit shutdown and destruction of the pool. Keep the case where a task has yet to submit work separate.

[With two workers](../reviews/repros/alpha-workers/drain/queued-pair.fa), the first queued job waits for a signal from the third. The second must finish to free a worker for the third. The results in await order are `1 1 2 2 3` on native at both levels on `5fff5e1ba`. Bun and Node stop with 101. Moving shutdown after all awaits gives those results on all four builds. Do not serialize completion across workers.

Close a pool with one busy worker and no backlog. Expire the assignment before delivering its reply. On `c823d22e8` the original worker exits but its replacement remains alive in the free list. Require no live replacement after the last job. Contrast this with closure while one accepted job still needs a worker. That job must run once. Repeat both cases after cancelling the running caller.

Check [effects visible on return](Wait%20for%20admitted%20JavaScript%20pool%20work%20before%20shutdown%20returns.md) separately, including a pool with no queued jobs. Verify that every accepted job can still complete when its result is awaited after shutdown.

Also exercise [a large queue of immediate jobs](Dispatch%20immediate%20JavaScript%20pool%20jobs%20without%20growing%20the%20call%20stack.md). The dispatch failure on Node already occurs before shutdown.

Check a cancelled caller before and after close. With an active method reply held and B queued, cancelling before close can start B prematurely. Closing first can discard B. Keeping the queue alone can also start B before the active method returns. Verify both orders together with [the worker release rule](Wait%20for%20a%20cancelled%20JavaScript%20pool%20call%20to%20release%20its%20worker.md). Until both hold, a private drain change cannot ship alone. [Implicit close on owner loss](Shut%20down%20JavaScript%20worker%20pools%20when%20their%20owner%20is%20destroyed.md) must use that same drain.

---
status: todo
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, javascript, concurrency, workers, cancellation]
---

# Drain queued jobs when a JavaScript worker pool shuts down

[Hold the only worker](../reviews/repros/alpha-workers/drain/Member.worker.fa) until [two more jobs are queued](../reviews/repros/alpha-workers/drain/main.fa). Release the worker and shut down the pool. Every submitter has returned its job. On `1a904fba1` both checks succeed. Native prints 1, 2 and 3 at both optimization levels. Bun and Node print 1 and stop with code 101 while awaiting the second job. Cancelling just that job before releasing the worker leaves the third stuck as well. Native then prints 1 and 2. Waiting for all the results before shutdown succeeds everywhere.

[Shutdown](../../documentation/advanced/concurrency.md#3-worker-pools) waits for admitted work, including queued jobs. Each live job must finish once in queue order. Cancelled jobs must not run or strand their neighbors. Preserve the results or errors for later awaits. Stop workers once they finish. Check a single active job, several workers, idle pools, cancellation, failures, explicit shutdown and destruction of the pool. Keep the case where a task has yet to submit work separate.

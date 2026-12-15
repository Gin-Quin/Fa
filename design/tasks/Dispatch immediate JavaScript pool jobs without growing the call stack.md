---
status: todo
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, javascript, workers, concurrency, tests]
---

# Dispatch immediate JavaScript pool jobs without growing the call stack

[Queue 4,096 immediate jobs behind a held worker](../reviews/repros/alpha-workers/dispatch/immediate.fa), then release the [worker](../reviews/repros/alpha-workers/dispatch/Member.worker.fa) and await all results before shutdown. The jobs fit the configured queue. No submitter needs to withdraw. On `8cf0cddbc` Node stops with `RangeError` on both readable and minified output. Bun and both native builds print 42 and 4096. Replacing both occurrences of 4096 by 64 gives 42 and 64 everywhere.

Keep dispatch stack usage independent of the number of immediately completed jobs. Preserve FIFO admission, capacity grants and independent worker progress, including completion during dispatch. Verify the values and order as well as the count. Exercise mixed success, failure and cancellation, and a queue that accepts new jobs during dispatch. Include [draining on shutdown](Drain%20queued%20jobs%20when%20a%20JavaScript%20worker%20pool%20shuts%20down.md) once supported.

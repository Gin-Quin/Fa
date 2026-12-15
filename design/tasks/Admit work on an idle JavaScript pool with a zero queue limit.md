---
status: todo
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, javascript, workers, concurrency, tests]
---

# Admit work on an idle JavaScript pool with a zero queue limit

[Submit one job to a free worker](../reviews/repros/alpha-workers/dispatch/zero.fa) with `maxQueueSize = 0`. The [worker](../reviews/repros/alpha-workers/dispatch/Member.worker.fa) returns its input. On `8cf0cddbc` the checker accepts this. Bun and Node stop with code 101 without calling the worker. Native prints 42 at both levels. Omitting the limit or setting it to 1 prints 42 everywhere. The same divergence occurs in a package, in both analysis paths and both JavaScript output modes.

An available worker must accept the first call without waiting for a queued job to make room. Clarify the meaning of zero on a busy pool in the [pool contract](../../documentation/advanced/concurrency.md#3-worker-pools) and keep both backends consistent. Native currently uses zero for an unlimited queue. Check a held reply with another submission, multiple workers, cancellation, FIFO order and the positive bound. Keep the [withdrawal of a suspended submitter](Pass%20available%20JavaScript%20pool%20capacity%20to%20the%20next%20live%20submitter.md) covered separately.

---
status: todo
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, native, concurrency, workers, ownership]
---

# Release native executors created inside worker threads

[Await a worker that submits to a child pool](../reviews/repros/alpha-workers/nested/await.fa). On `5fff5e1ba` the program prints 1 and 43 but the native leak checker reports two blocks and exits 102 at both optimization levels. Valgrind reports 448 bytes definitely lost and two open descriptors from the local executor. No cancellation is needed.

An executor allocated on a worker thread needs its own final cleanup once every producer has finished. Cover direct workers, pool workers and reusable parallel helpers, repeated submissions, timed work and cancellation. Check zero lost blocks and no extra descriptors. Avoid creating an executor during cleanup. Keep [blocking calls](../../documentation/advanced/concurrency.md) blocking.

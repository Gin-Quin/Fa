---
status: blocked
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, javascript, workers, ownership, cancellation]
---

# Return JavaScript pool jobs from started tasks

[Return a pool job](../reviews/repros/alpha-workers/submit/result.fa) from `start do { await pool.submit(work) }`. The parent completes normally before its caller awaits the job. At `5fff5e1ba` and `3153a5fa9`, Bun and Node give `Cancelled` and print −1. Native prints 42 at both optimization levels. The failure occurs even with an empty, unbounded queue and shutdown after both awaits. A started named function returning the job gives the same failure. Awaiting that function directly works.

Respect the [ownership of a task result](../../documentation/advanced/concurrency.md#tasks). A job transferred to the caller must remain awaitable after its creator ends. Retain cancellation when a job is still owned by the ending scope or its new owner drops it. Cover immediate and queued work, failure and a nested handoff. Compare [named locals](Transfer%20named%20task%20results%20out%20of%20started%20blocks.md) and an ordinary started child.

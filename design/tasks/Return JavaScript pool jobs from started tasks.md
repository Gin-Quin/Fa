---
status: blocked
priority: P1
milestone: alpha
area: Tasks
depends-on: ["[[Cancel tasks held in local collections on JavaScript]]"]
tags: [tasks, javascript, workers, ownership, cancellation]
---

# Return JavaScript pool jobs from started tasks

[Return a pool job](../reviews/repros/alpha-workers/submit/result.fa) from `start do { await pool.submit(work) }`. The parent completes normally before its caller awaits the job. At `5fff5e1ba` and `3153a5fa9`, Bun and Node give `Cancelled` and print −1. Native prints 42 at both optimization levels. The failure occurs even with an empty, unbounded queue and shutdown after both awaits. A started named function returning the job gives the same failure. Awaiting that function directly works.

Respect the [ownership of a task result](../../documentation/advanced/concurrency.md#tasks). A job transferred to the caller must remain awaitable after its creator ends. Retain cancellation when a job is still owned by the ending scope or its new owner drops it. Cover immediate and queued work, failure and a nested handoff. Compare [named locals](Transfer%20named%20task%20results%20out%20of%20started%20blocks.md) and an ordinary started child.

Keep [an unexecuted transfer](../reviews/repros/alpha-workers/submit/held-job.fa) as a cancellation control. The local still owns the job when the caller cancels its parent. Bun and Node print `false` on `9eb987c3a`. A possible transfer cannot remove the obligation to cancel at the actual wait. In contrast, the returned job has already left the scope. Base ownership on executed transfers and the cleanup of [live local scopes](Cancel%20tasks%20held%20in%20local%20collections%20on%20JavaScript.md).

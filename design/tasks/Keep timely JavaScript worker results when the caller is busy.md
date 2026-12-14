---
status: todo
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, workers, concurrency, tasks, cancellation]
---

# Keep timely JavaScript worker results when the caller is busy

Run [the deadline example](../reviews/repros/alpha-workers/deadline/application/main.fa) on Bun and Node. At `1a904fba1` the 20 ms job in a warmed pool succeeds normally. When the main thread is busy for 500 ms after the [worker signals](../reviews/repros/alpha-workers/deadline/application/Clock.worker.fa), the same job has already completed but is reported as a timeout. The counter shows 2 before the await, the job gives `-1`, and the next call sees 0. Expect a result and state of 1 in both runs. Both 320 ms jobs must time out under the 200 ms budget.

Apply the [timeout rule](../../documentation/advanced/concurrency.md#3-worker-pools) independently of delayed delivery of a result or timer. Preserve cancellation, replacement and genuine timeouts, including jobs still running. Check a delayed caller and back-to-back work with deterministic synchronization. See [the inverse native case](Expire%20late%20native%20worker%20results%20when%20the%20caller%20is%20busy.md).

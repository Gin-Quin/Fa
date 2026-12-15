---
status: todo
priority: P1
milestone: alpha
area: JavaScript
depends-on: ["[[Wait for a cancelled JavaScript pool call to release its worker]]", "[[Drain queued jobs when a JavaScript worker pool shuts down]]", "[[Run JavaScript pool submissions on the assigned worker]]", "[[Release shared guards when a JavaScript pool job expires]]"]
tags: [javascript, workers, concurrency, tasks, cancellation]
---

# Keep timely JavaScript worker results when the caller is busy

Run [the deadline example](../reviews/repros/alpha-workers/deadline/application/main.fa) on Bun and Node. At `1a904fba1` the 20 ms job in a warmed pool succeeds normally. When the main thread is busy for 500 ms after the [worker signals](../reviews/repros/alpha-workers/deadline/application/Clock.worker.fa), the same job has already completed but is reported as a timeout. The counter shows 2 before the await, the job gives `-1`, and the next call sees 0. Expect a result and state of 1 in both runs. Both 320 ms jobs must time out under the 200 ms budget.

Apply the [timeout rule](../../documentation/advanced/concurrency.md#3-worker-pools) independently of delayed delivery of a result or timer. Preserve cancellation, replacement and genuine timeouts, including jobs still running. Check a delayed caller and back-to-back work with deterministic synchronization. See [the inverse native case](Expire%20late%20native%20worker%20results%20when%20the%20caller%20is%20busy.md).

[Run a synchronous body](../reviews/repros/alpha-workers/drain/compute.fa) in a warmed pool with a 200 ms timeout. It computes for 400 ms and never invokes a method. On `1a904fba1` and `5fff5e1ba`, Bun and Node print 1, 42 and 2, accepting the late job and keeping the old state. Native prints 1, −1 and 1 at both levels, handling `WorkerTimeout` and using fresh state. At 20 ms all four runs print 1, 42 and 2. A deadline must cover the whole submitted function, including work before, between and after worker calls.

For the synchronous body, check [native JIT termination](Keep%20native%20JIT%20code%20alive%20through%20the%20last%20worker%20exit.md) separately. The correct native lines alone do not establish a successful exit.

Verify cancellation of the executing callback as well as the reported timeout. Suspend a submitted function on a receive from an empty local buffered channel. Expire it, then send 7. On `c823d22e8` the expired callback consumes the value and continues. The next live reader must receive 7 instead.

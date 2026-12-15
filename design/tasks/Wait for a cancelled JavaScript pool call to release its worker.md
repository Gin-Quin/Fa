---
status: blocked
priority: P1
milestone: alpha
area: Tasks
depends-on: ["[[Pass available JavaScript pool capacity to the next live submitter]]", "[[Drain queued jobs when a JavaScript worker pool shuts down]]", "[[Release shared guards when a JavaScript pool job expires]]"]
tags: [tasks, javascript, concurrency, workers, cancellation]
---

# Wait for a cancelled JavaScript pool call to release its worker

[Start two jobs](../reviews/repros/alpha-workers/drain/cancel-active.fa) with one worker. An atomic [gate](../reviews/repros/alpha-workers/drain/Member.worker.fa) holds the first method. The second submitted function increments a counter on entry, before calling the worker. Cancel the first job and yield while its method is still held.

On `1a904fba1` and `5fff5e1ba`, Bun and Node print 1 before the gate opens. The second function has already started. Native prints 0 at both optimization levels. After the gate opens all four runs print 2 for the worker state and 1 for the counter. Without cancellation, all four print 0 before opening the gate, then 1, 2 and 1.

A submitted function needs a [free worker](../../documentation/advanced/concurrency.md#3-worker-pools). Cancelling the caller's wait does not free a worker that is still executing a method. Release each worker exactly once after the operation finishes. Test both orders of cancellation and return, failure, a cancelled job still waiting in the queue, a second free worker and a replacement after a timeout. Preserve timely progress for unrelated jobs.

Hold a reply that has been produced but has yet to reach the pool. With one worker and space for one queued job, the second submission returns a task whose body waits for the worker. The third submission waits for room in the queue. Distinguish cancellation while loading a method from cancellation after dispatch. An outstanding reply still occupies its worker even after its caller stops listening. A retired worker's late reply must leave its replacement and any new owner untouched.

Before combining cancellation with an outstanding reply, verify that a waiting submitter can withdraw, shutdown drains the admitted queue and an expired worker releases its own guards. The last two must also hold when cancellation happens after method entry but before expiry.

Hold a committed reply with a live job queued on the same worker. Test explicit close on both sides of cancellation, with and without a backlog. If the reply arrives before expiry, the successor uses the same worker after release. If the assignment expires first, start the successor on a fresh worker. A closed pool without outstanding work must retain no replacement. Check cancellation remains terminal in both orders.

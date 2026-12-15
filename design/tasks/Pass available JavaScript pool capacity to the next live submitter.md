---
status: todo
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, javascript, workers, concurrency, cancellation]
---

# Pass available JavaScript pool capacity to the next live submitter

[Cancel the first of two submitters waiting for room](../reviews/repros/alpha-workers/room/main.fa) behind a busy worker and one queued job. Both started functions await their own jobs before returning. On `5fff5e1ba` and `b18e88230`, Bun and Node print 42 and `job 1`, then stop with 101. Native prints `job 3` and exits normally at both levels. Keeping both submitters or cancelling only the second works everywhere.

Cancellation of the queued job does not repair this. Cancel it immediately before or after cancelling the first waiter and remove the await of that job. Both JS engines still stop at 101 after 42. Both native builds finish with `job 3`.

Respect [the queue limit](../../documentation/advanced/concurrency.md#3-worker-pools) through withdrawal. A cancelled waiter must leave the line and pass on any unused grant, even if selected just before cancellation. Verify a surviving waiter runs once, no cancelled job enters work and repeated withdrawals cannot strand a free worker. Keep the queue bounded when new callers arrive.

With one waiting place, hold the first worker reply and queue one job returning 42. Let two further submitters ask for admission, then cancel the earlier waiter and deliver the reply. On `c823d22e8` the later waiter can remain suspended with free capacity. Check the same order when the original caller cancels during the held reply. The surviving submitter must run once.

Also try a nested submission with its own caller. Hold the inner pool's reply, queue B, then let an outer callback C and a surviving caller D wait for room. Cancel C directly or through its parent and release the reply. On `8cf0cddbc` only B runs. D remains waiting while the pool has capacity. Expect B then D, with a single result of 43. Repeat with C selected before its cancellation and with a competing new arrival.

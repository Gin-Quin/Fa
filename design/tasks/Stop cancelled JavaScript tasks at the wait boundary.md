---
status: todo
priority: P1
milestone: alpha
area: Tasks
depends-on:
  - "[[Check cancellation before registering JavaScript waits]]"
tags: [javascript, tasks, concurrency, cancellation]
---

# Stop cancelled JavaScript tasks at the wait boundary

[Cancellation](../../documentation/advanced/concurrency.md#cancelling-a-task) can be requested while a task is running. It takes effect at the next suspension or exit. A [running owner](../reviews/repros/alpha-collection/running-transfer.fa) must still be able to transfer a live task before then. Preserve `waiting true` after that transfer.

With a [directly held child](../reviews/repros/alpha-channels/rendezvous/cancel-running.fa), cancellation while the parent is running takes effect too early. Bun and Node at `e01187949` print `before false` and `waiting false`. Native O0 and O3 print `before true` and `waiting false`. Keeping the child in an array or omitting the cancellation gives the latter result on every build. The child can receive until the next suspension.

A task whose wait has resolved remains suspended until it actually resumes. A cancellation in this interval must prevent user code from resuming. Preserve ready operations, consumed results and the lifetimes of running borrowers. Check both success and failure across nested calls. Keep an awaited task until the caller takes its result or cancels the wait. Release an untaken result exactly once.

Check resources acquired during a wait too. Cancel after a successful lock but before a budget yield resumes. The wait still owns the undelivered value. It must release the guard once. Test a successful handoff and a result already taken by its owner. Distinguish cancellation at this boundary from [discarding a completed result](Release%20unclaimed%20mutex%20guards%20returned%20by%20JavaScript%20tasks.md).

Cover [channel delivery](Keep%20a%20delivered%20channel%20item%20until%20the%20JavaScript%20receiver%20resumes.md) separately. A stopped waiter cannot abandon a delivered value.

Check [a direct `await start` after self-cancellation](../reviews/repros/alpha-collection/await-start.fa) when deciding where a task stops. At `699e69655`, Bun, Node and web print `call`, `continued`, `cancelled`. Native O0 and O3 omit `continued`. With `await maybe(false)` all print `continued` because the call never waits. With `let child = start maybe(false)` followed by `await child` all print only `cancelled`. The [immediate call rule](../async.md#12-execution-rules) must preserve cancellation across engines.

[Withdraw a join after suspension](../reviews/repros/alpha-collection/withdraw.fa). The consumed child is waiting on a channel. At `699e69655`, Bun and Node print `now true`, `later false`, `cancelled`. Expect `now false` too, as on native. The cancelled wait must release its child before the cancelling code can send again.

[Compare direct starts of a call, a function value and a block](../reviews/repros/alpha-collection/starts.fa). In case 2 only JavaScript prints `continued 2` before cancellation. In cases 4 through 6 only native prints `simple`, `call` and `block` respectively. Apply the same immediate execution and cancellation rules across these forms. Preserve agreement for cases 1, 3 and 7.

[Withdraw just after granting a lock](../reviews/repros/alpha-collection/lock-grant.fa). On `70d392588` Bun and Node print `now -1`, `cancelled`, `later 42`. Require `now 42` as on native O0 and O3. Calling cancel twice must have the same effect. If a second waiter is queued, it gets the guard once and an immediate probe cannot take its place. Keep the guard owned by the wait until the caller takes it, including after the helper resolves.

[Acquire a free lock across a yield](../reviews/repros/alpha-collection/lock-budget.fa). After 126 earlier lock operations, Bun and Node print `cancelled` then `free false`. Require `free true` even if cancellation stops the task before it takes its guard. Preserve a successful immediate acquisition with no intervening wait. Vary the earlier operation count and repeat with channel sends. Keep this task open for running tasks, joins and other waits after guard delivery is fixed.

Check [first dispatch of immediately awaited starts](Preserve%20ready%20order%20for%20immediately%20awaited%20starts.md) separately. In the seven start cases above only case 1 may reach `continued`. Keep the body from running in cases 2 through 7. A plain call can finish in its caller. If a sibling cancels the caller while it is suspended between return and resumption, no caller code may run after that cancellation.

Preserve [local waiters during promotion](Keep%20local%20waiters%20when%20a%20JavaScript%20handle%20becomes%20shared.md), including a guard handed to a waiter before the mutex becomes shared. After a [worker receives a mutex](../reviews/repros/alpha-collection/lock-ready/application/main.fa), 30,000 ready acquisitions in recursive async calls must still print 7 then 30000 and exit normally. At `3fdd2a9fe` Bun, Node and native at O0 and O3 pass. The trial at `37275d574` loses the scheduling break and exhausts the JavaScript stack.

Count successful ready acquisitions against the same yield budget on either backing. At a forced yield the existing wait keeps any acquired guard until the caller takes it or cancellation releases it. A failed attempt must not consume the budget. Check 126 and 127 prior operations under contention, with a pending stop and on immediate success. Preserve local handoff on every release. Keep this action open through the other wait boundaries.

[Check a loop before its time budget expires](../reviews/repros/alpha-collection/sample-turn.fa) with a sibling waiting to cancel the owner. At `e4f44c5b2`, keep the JavaScript clock fixed so the first sample cannot require a yield. At 128 iterations Bun and Node print `entry, count 128, other, cancelled`. At 129 both print `entry, other, count 129, cancelled`. Without cancellation, `other` still moves before the count. A sample within budget must leave the task running. When the [loop does yield](../../documentation/advanced/concurrency.md#letting-other-tasks-run), stop a cancelled task before resuming the body. Apply the same resumption check to timers and retries.

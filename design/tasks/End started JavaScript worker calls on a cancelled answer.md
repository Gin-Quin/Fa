---
status: blocked
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, javascript, workers, cancellation, concurrency]
depends-on: ["[[Cancel the executing JavaScript pool callback on expiry]]", "[[Cancel tasks held in local collections on JavaScript]]"]
---

# End started JavaScript worker calls on a cancelled answer

In a pool with one worker, start two detached methods from one submitted callback. Hold the first reply in transit while the second method waits. Leave the callback pending. Expire the assignment, deliver the old reply and submit a constant job to the replacement. On `c823d22e8` both Bun and Node run the new job and return 43, but two detached tasks remain live, neither completion listener runs and both waits remain installed. Repeating this with explicit cancellation also needs coverage once the [worker stays occupied](Wait%20for%20a%20cancelled%20JavaScript%20pool%20call%20to%20release%20its%20worker.md).

A worker reporting cancellation of a started method must end that task through [ordinary cancellation](../../documentation/advanced/concurrency.md#tasks). Expect one notification for each task, no retained wait and the original live count. The submitted job still reports its own timeout. Check a kept result, a reply during submission to a retired worker, a previously cancelled start, ordinary success, a thrown error and late delivery. Preserve the behavior of an awaited call that unwinds through cleanup.

Check the [expired pool callback](../reviews/repros/alpha-workers/expired-settled/application/main.fa) on Bun and Node, both readable and minified. On `8cf0cddbc` it prints `0`, `-1` and `43`. Notifying both started tasks while retiring the worker can complete the callback's suspended join and let it print `Cancelled1` twice before `-1`. The [fresh inputs](../../documentation/advanced/concurrency.md#awaiting-several-tasks) make each value an integer here. Keep this program legal. An expired callback must stop at its wait even if a notification finishes the join. Keep both notifications for independent tasks. Repeat with one input, a timely reply and cancellation before the timer.

[End the expired callback](Cancel%20the%20executing%20JavaScript%20pool%20callback%20on%20expiry.md) before answering the started calls. Check an independently owned task, a detached task and a join held in a local collection. Repeat on the first submission and after warming the same pool. Each live method task must receive one terminal notification.

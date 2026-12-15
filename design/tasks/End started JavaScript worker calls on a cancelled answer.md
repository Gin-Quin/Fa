---
status: blocked
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, javascript, workers, cancellation, concurrency]
---

# End started JavaScript worker calls on a cancelled answer

In a pool with one worker, start two detached methods from one submitted callback. Hold the first reply in transit while the second method waits. Leave the callback pending. Expire the assignment, deliver the old reply and submit a constant job to the replacement. On `c823d22e8` both Bun and Node run the new job and return 43, but two detached tasks remain live, neither completion listener runs and both waits remain installed. Repeating this with explicit cancellation also needs coverage once the [worker stays occupied](Wait%20for%20a%20cancelled%20JavaScript%20pool%20call%20to%20release%20its%20worker.md).

A worker reporting cancellation of a started method must end that task through [ordinary cancellation](../../documentation/advanced/concurrency.md#tasks). Expect one notification for each task, no retained wait and the original live count. The submitted job still reports its own timeout. Check a kept result, a reply during submission to a retired worker, a previously cancelled start, ordinary success, a thrown error and late delivery. Preserve the behavior of an awaited call that unwinds through cleanup.

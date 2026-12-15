---
status: blocked
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, javascript, workers, cancellation, concurrency]
depends-on: ["[[Pass available JavaScript pool capacity to the next live submitter]]", "[[Destroy undelivered channel items on JavaScript]]", "[[Keep a delivered channel item until the JavaScript receiver resumes]]"]
---

# Cancel the executing JavaScript pool callback on expiry

Verify cancellation of the executing callback as well as the reported timeout. Suspend a submitted function on a receive from an empty local buffered channel. Expire it, then send 7. On `c823d22e8` the expired callback consumes the value and continues. The next live reader must receive 7 instead.

A [pool timeout](../../documentation/advanced/concurrency.md#3-worker-pools) must end a live job once with `WorkerTimeout`. Stop its body at the wait, withdraw that wait and unwind its owned work before delivering cancellation to outstanding method calls. Preserve the outcome of an earlier cancellation and let a live replacement use fresh state. Do not let a timer, reply or release for the old assignment complete another job.

Repeat with a send to a full channel, a sleep, a pending lock, a nested submission and each kind of task join. On `8cf0cddbc` a cancelled answer can reach a catch handler inside the expired callback. Sending 7 from cleanup must also leave it available to the next reader. Check a delayed callback with a ready result and a pending method, including a moved task in a collection. No continuation of the expired body may run. Check one cleanup of every untaken result and no destruction of a transferred value. Keep ordinary replies, explicitly thrown errors, live cancellation handling and detached task ownership intact.

See [the started method example](End%20started%20JavaScript%20worker%20calls%20on%20a%20cancelled%20answer.md) for a separate failure when those tasks receive notifications.

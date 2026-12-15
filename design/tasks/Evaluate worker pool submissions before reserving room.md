---
status: done
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, native, concurrency, workers, cancellation]
---

# Evaluate worker pool submissions before reserving room

With one queue slot, [the first argument waits for a signal](../reviews/repros/alpha-workers/submit/overtake.fa). A second submission must finish before the signal is sent. On `1a904fba1` Bun and Node print `select`, `waiting`, `42`, `42`. Native at both optimization levels stops with a full queue (101) after `waiting`. Even [cancelling the first submitter](../reviews/repros/alpha-workers/submit/cancel.fa) leaves the queue full. An early return during argument evaluation has the same effect.

Evaluate the receiver and work expression once in call order before taking a slot. A nested call to the same pool must progress, including a blocking submission on native. Keep the evaluated closure alive across a wait for room and release it on cancellation or any other exit before transfer. Check cleanup while waiting and after a grant, full queues, worker handoff and genuine deadlocks. The separate [publication problem](Unlink%20a%20cancelled%20native%20wake%20exactly%20once.md) concerns a task that already has a wait.

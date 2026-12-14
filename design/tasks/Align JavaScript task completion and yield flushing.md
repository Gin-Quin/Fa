---
status: backlog
priority: Non classée
area: Tasks
tags:
  - javascript
  - concurrency
  - native
  - tasks
---

# Align JavaScript task completion and yield flushing

**On JavaScript, a task's end flushes a microtask after its body, and a cooperative yield doesn't flush.**
`faSettle` runs from the body's promise, so a ready task takes its turn with the block pending, where native flushes at the coroutine's end: `design/reviews/repros/reactive-wait-flush/review-1/task-end-interleave.fa` (`start do`: Bun `block wrote`, `sixth runs`, `count 111`; native `count 111` before `sixth runs`) and `design/reviews/repros/reactive-wait-flush/review-1/task-end-kinds.fa` (an error after a wait). See also [awaited statement completion](Align%20awaited%20statement%20completion%20on%20JavaScript.md). Flushing at the start of a task's turn (`faRunTask`, `faAlive`) repairs the first, not the second. Likewise a task awaited at once starts in a microtask on JavaScript, at once natively: a ready task runs before its body on JavaScript only (on `main` too), and its end's flush comes with it (`design/reviews/repros/reactive-wait-flush/review-1/immediate-order.fa`: `ready runs`, `count 10`). Also: `faCoop` (after 4 ms) and the native coop budget (2 ms) hand the thread over without a flush; the analyzer's back-edge forget covers the facts, the references and the iterations (`mark_flushed_references`, review 5 of reactive-wait-flush), only the order of the blocks differs; the `REF001` it gives quotes the whole loop as the cause (`flush-point-facts.fa`, `referenceAcrossLoop`): name the back-edge instead, and a loop with an `await` in it gets two `REF012`, one at the back-edge and one at the `await` (`design/reviews/repros/reactive-wait-flush/review-5/back-edge-check.fa`, `iterationAwait`).

[Returned tasks and cancellation](../todo.md#Returned%20tasks%20and%20cancellation)

---
status: blocked
priority: P1
milestone: alpha
area: Tasks
depends-on:
  - "[[Drop JavaScript record tasks in the required order]]"
  - "[[Stop cancelled JavaScript tasks at the wait boundary]]"
tags:
  - javascript
  - concurrency
  - collections
  - tasks
  - cancellation
  - ownership
---

# Cancel tasks held in local collections on JavaScript

**On JavaScript, a task held by a local collection of a cancelled starter still takes a value and runs until the starter's drops (js-task-holder-owner, 2026-12-11; review 1).**
Since js-task-holder-owner a task that is not held by a plain local of its starter has no owner task (`task_owner`, `generate/tasks.rs`): `tasks.push(start child())` is cancelled when the cancelled starter unwinds at its wait (its scope's drops), a few microtasks after the cancel; meanwhile a value the canceller sends reaches the child, which prints: Bun and Node `left in the channel: 1`, `collected received`, `end`; native and wasm (the frame destroyed at the cancel) and the base `left in the channel: 2`, `end`: `design/reviews/repros/js-task-holder-owner/local-collection-cancel.fa`. The architect's follow-up (`fa-lead/reports/architect-four-questions.md`, question 2): a set of owned tasks that follows the values (released where a task value leaves a frame, adopted where one enters), so that `faCancel` of the starter cancels what its frame holds at once.

Use the same live cleanups that would run on leaving the suspended scopes normally. The obligations belong to the current owners, including unnamed values such as a [loop source](../reviews/repros/alpha-collection/loop-temporary.fa), an [omitted field](../reviews/repros/alpha-collection/unused-field.fa) or an [unnamed argument](../reviews/repros/alpha-collection/unnamed.fa). Each of these leaves a child waiting on Bun at `1a904fba1` where native prints `waiting false`.

The [destruction order](../reviews/repros/alpha-collection/order.foreign.fa) must be `envelope 1`, `ticket 2`, `ticket 1` exactly once before the canceller continues. At `1a904fba1` Bun prints `after cancel` before all three lines. Native prints it after all three. Both print `after await` last. A separate pass stopping children early breaks this order and can cancel tasks during a transfer. Wait for the ordinary drop and wait boundary prerequisites.

A [child already waiting to send](../reviews/repros/alpha-channels/rendezvous/received-nested.fa) must disappear from the channel before the parent's cancellation returns. Expect `none`, including when the child is in an array. With capacity one and 0 buffered before starting the parent, read twice. Native prints 0 then `none` at both levels. Bun and Node on `632e147bf` print 0 then 1. Keeping the child in a plain local or yielding before the probe masks the difference.

Hold a join in a local collection while its owner sleeps. One input already owns a successful 42 and another awaits a worker method. Cancel the owner, then deliver cancellation of the pending method. Include a join outside the registered child list and check that it cannot outlive the collection. Require cleanup of the untaken successful value once and no attempt to clean a cancellation as a successful result. Check a moved operand as well as a fresh one.

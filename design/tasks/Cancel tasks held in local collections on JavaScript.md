---
status: blocked
priority: P1
milestone: alpha
area: Tasks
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

Paused during review on 2026-12-14 for a common ownership rule. A running task cancelled by code it calls must still be able to transfer a child before it stops at its next wait or return. Preserve tasks owned by other frames, recursively held tasks and named union payloads. Cancellation must preserve destruction order for completed task results and the enclosing resource.

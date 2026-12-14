---
status: todo
priority: P1
area: Reactivity
tags:
  - concurrency
  - javascript
  - native
  - reactivity
  - cancellation
---

# Skip pending observers when their task is cancelled

**On JavaScript, a `watch` block of a task cancelled by another block of the same flush still runs once.**
A module-level `watch` cancels, when `trigger` becomes 1, a task whose own `watch` reads `trigger` too: natively the cancelled task's scope ends at once and its pending block doesn't run; on Bun the task ends after the flush, so its block runs once more for 1. `packages/analyzer/tests/cases/advanced/11-reactivity/watch-cancels-pending-owner.fa` prints nothing for 1 so that both agree (its comment says why); remove the `if` there with the fix (dispose the scope's blocks when the task is cancelled, as natively).

[Reactive reads and subscriptions](../todo.md#Reactive%20reads%20and%20subscriptions)

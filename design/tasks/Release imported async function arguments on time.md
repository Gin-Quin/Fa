---
status: backlog
priority: Non classée
area: Tasks
tags:
  - concurrency
  - ownership
  - calls
  - tasks
---

# Release imported async function arguments on time

**On JavaScript, a task started through the value of another file's async function destroys its arguments late.**
`await launch(shown, 10)` with `shown` exported by another file and `launch` running `start run(Resource { value = … })`: Bun destroys each argument once, but when the task's promise resolves, after the other tasks of the turn (`shown 10`, `local 11`, `drop 11`, `shown 12`, `launched 10`, `drop 10`, `drop 12`); natively right after each task's print. The value of an imported async function is its promise export (`faPromise`), which has no `$async`: `async_function_value` (`codegen-js` `generate/tasks.rs`) knows this file's instances only, so `faStartValue` runs it through `faStartCall` and `faEnd` destroys. Give the value its imported async instance (`name$async`), marked `faTakes` like the others. Program: `design/reviews/repros/js-detached-arguments/review-3/two-files/main.fa`.

[Detached calls and argument lifetime](../todo.md#Detached%20calls%20and%20argument%20lifetime)

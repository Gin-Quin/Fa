---
status: backlog
priority: Non classée
area: Tasks
tags:
  - javascript
  - concurrency
  - calls
  - tasks
---

# Align awaited statement completion on JavaScript

**On JavaScript, the statement of an awaited call ends a microtask after the callee returns.**
Two tasks each running `await inner(Resource { value = 9 })` (`inner` yields once): natively each task's statement destroys its temporary as `inner` returns (`inner 9`, `drop 9`, `outer`, then the other task), on Bun the second task resumes in between (`inner 9`, `inner 9`, `drop 9`, …): the caller's continuation waits for the callee's promise. Each destroy runs once; only the order across tasks differs. Program: `design/reviews/repros/js-detached-arguments/engineer/awaited-temporary-order.foreign.fa`.

[Detached calls and argument lifetime](../todo.md#Detached%20calls%20and%20argument%20lifetime)

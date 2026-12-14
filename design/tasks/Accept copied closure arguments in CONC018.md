---
status: backlog
priority: Non classée
area: Closures
tags:
  - checks
  - ownership
  - calls
  - closures
---

# Accept copied closure arguments in CONC018

**`CONC018` refuses a closure that copies, given to a function returning a task (on `main` since E3l; found by the landing of closure escape, 2026-12-02).**
`function startRead = (read: Callback): Task<Integer> => start later(read)`, then `startRead(() => value + 1)`: "this task borrows `() => value + 1`, a temporary value destroyed at the end of the statement". But `read` is kept (a started call keeps what it is given), so the lambda copies its captures and the task borrows nothing. The task-borrow check should skip a closure argument the escape fact says copies. Program: `design/reviews/repros/closure-escape-landing/conc018-copying-lambda.fa`.

[Escaping functions and stored tasks](../todo.md#Escaping%20functions%20and%20stored%20tasks)

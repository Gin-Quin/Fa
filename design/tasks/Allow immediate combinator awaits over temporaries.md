---
status: backlog
priority: Non classée
area: Tasks
tags:
  - concurrency
  - calls
  - ownership
  - tasks
---

# Allow immediate combinator awaits over temporaries

**Tasks over temporaries awaited through a combinator in the statement (false refusal, sound; task-borrows-call-outputs, 2026-12-09).**
`await Task.all([start upload([1]), start upload([2])])` is `CONC018` on `main`, and since call-outputs `await Task.all([[1], [2]].map((row) => start upload(row)))` too (the callback's tasks borrow the temporary receiver): the `await` of a combinator doesn't excuse the temporaries of the tasks given to it, as `await start f(temporary)` does. Same for `items.values().map(transform).toArray()` in a generic function whose `transform` returns a type parameter (the temporary iterator; `review-2/b1-false-refusals.fa` line 11).

[Ownership, explicit copies, Set and with](../todo.md#Ownership,%20explicit%20copies,%20Set%20and%20with)

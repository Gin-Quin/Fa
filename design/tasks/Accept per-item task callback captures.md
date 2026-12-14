---
status: backlog
priority: Non classée
area: Tasks
tags:
  - concurrency
  - calls
  - checks
  - tasks
---

# Accept per-item task callback captures

**A capture of a callback starting one task per item is `CONC018` (false refusal, sound; task-borrows-call-outputs review 1, 2026-12-09).**
`await Task.all(rows.map((row) => start send(row, options)))` with `options` a local: the lambda's task leaves it over a capture (`review-1/h1-false-refusals.fa` lines 16, 23). A lambda given directly to a call could lend its captures to the call's result, as `start_task_borrows` reads `called_closures`; until then, start the tasks in a loop. Likewise a generic helper whose result may be a task (`<Seed, Made>(seed, make) => { mutable current = seed; make(current) }`, line 58: `CONC018` on `current`) until the instantiation is known; and generic composition, `second(first(input))`, `change(change(value))` (`review-4/b1-composition.fa` lines 10, 11: the temporary, and the parameter given to the function value), which the loop-variable rule doesn't lift. Also refused since call-outputs, sound: a task given to a local function value, even awaited in the statement (`let consume = wait; await consume(start upload(local))`: the function value has no fact, so it keeps the task outside; `review-2/b1-false-refusals.fa` lines 42, 50). (Its line 31 and the generic loop helpers of `review-3/b1-generic-loops.fa` are accepted since task-borrows-module-effects: a `for` variable designates the tasks of its iterable.)

[Ownership, explicit copies, Set and with](../todo.md#Ownership,%20explicit%20copies,%20Set%20and%20with)

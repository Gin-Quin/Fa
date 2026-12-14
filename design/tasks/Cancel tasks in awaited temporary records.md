---
status: todo
priority: P3
area: Tasks
tags:
  - concurrency
  - types
  - javascript
  - tasks
  - cancellation
  - ownership
---

# Cancel tasks in awaited temporary records

**On JavaScript, an awaited temporary holding only a task, as a `when` subject or read for a field, is never cancelled.**
`when await makeHolder(6) is { … }` and `(await makeHolder(7)).value` with `Holder = { value: Integer, task: Task<Integer> }`: Bun and Node print `computed 6` and `computed 7` after `end`, native and wasm cancel both. argument-owner-record made a statement temporary's drop `owned_drop` (`temporary_resource_drop`); `temporary_access` and the receiver temporary (`generate/resources.rs`) still ask `drop_function`, which a value holding a task and no resource doesn't have: give them `owned_drop` too. `design/reviews/repros/argument-owner-record/task-temporaries.fa`.

[Returned tasks and cancellation](../todo.md#Returned%20tasks%20and%20cancellation)

---
status: backlog
priority: Non classée
area: Tasks
tags:
  - ownership
  - checks
  - concurrency
  - tasks
---

# Allow reassignment after a kept start takes ownership

**A name moved into a kept start's owning parameter can't be given a new value while the task runs (`REF013`, a sound false refusal; found by conc018-owned-temporary, 2026-12-11).**
`mutable held: Task<Integer> | Resource = …`, `let task = start last(held)`, then `held = Resource { value = 2 }`: "`held` is modified by `task`" (reported twice), though `held` was moved into the task, which owns the old value: the started call's effects count the moved argument as written. `design/reviews/repros/conc018-owned-temporary/reassign-moved.foreign.fa`.

[Task ownership and requirements](../todo.md#Task%20ownership%20and%20requirements)

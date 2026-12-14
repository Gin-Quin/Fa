---
status: backlog
priority: Non classée
area: Tasks
tags:
  - concurrency
  - calls
  - tasks
---

# End synchronous module writes after task storage

**A call that stores a task can hold a synchronous module write too long.**
In `design/reviews/repros/safety2-siblings/synchronous-write.fa`, `add` updates `total` itself and stores a task that never touches it. The analyzer applies all of the call's module writes to the stored task, so it refuses the following read with `REF013`. Distinguish changes the stored task can make from changes that finish during the call.

[Ownership, explicit copies, Set and with](../todo.md#Ownership,%20explicit%20copies,%20Set%20and%20with)

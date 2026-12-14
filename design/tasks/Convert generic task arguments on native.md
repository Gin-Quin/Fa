---
status: backlog
priority: Non classée
area: Tasks
tags:
  - native
  - concurrency
  - generics
  - tasks
---

# Convert generic task arguments on native

**Native cannot convert some generic task arguments.**
In `design/reviews/repros/safety5-settled/builder.foreign.fa`, a generic builder returning a task passes checking and Bun prints `outcomes 2` then `drop 1`. Native refuses the task conversion. In `design/reviews/repros/safety5-settled/empty.foreign.fa` even an empty array of tasks cannot enter the generic parameter. Bun prints `empty 0`.

[Detached calls and argument lifetime](../todo.md#Detached%20calls%20and%20argument%20lifetime)

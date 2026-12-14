---
status: backlog
priority: Non classée
area: Calls
tags:
  - ownership
  - concurrency
  - unions
  - calls
---

# Avoid cascading errors when copying task unions

**`copy` of a local union holding a task also reports a wrong `MEM002`.** `let held: Task<Integer> | Integer = start compute(6)`, `let other = copy held`: `MEM003` as it should, plus `MEM002` "`copy held` reaches `held` through a conditional or an optional chain", though `held` is a plain local. `design/reviews/repros/native-union-task/copy-union.fa`.

[Calls, callbacks and generic lifetimes](../todo.md#Calls,%20callbacks%20and%20generic%20lifetimes)

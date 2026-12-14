---
status: backlog
priority: Non classée
area: Closures
tags:
  - checks
  - types
  - ownership
  - closures
---

# Check computed temporaries passed to mutating parameters

**A temporary that is not a literal given to a `mutates` parameter is accepted, its change lost.** `grow(copy list)` and `grow(if flag { [1] } else { [2] })` (an object literal in an `if` too) pass `fa check`: `temporary_mutated` judges literals only (and a call's result is accepted by decision). Decide whether a `copy` and a conditional of temporaries are `EF012`.

[Escaping functions and stored tasks](../todo.md#Escaping%20functions%20and%20stored%20tasks)

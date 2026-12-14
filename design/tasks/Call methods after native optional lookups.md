---
status: backlog
priority: Non classée
area: Ownership
tags:
  - native
  - calls
  - types
  - ownership
---

# Call methods after native optional lookups

**A native optional lookup cannot call a method on a required child field.**
In `design/reviews/repros/safety5-optional/child.foreign.fa`, Bun runs `items.get(0)?.inside.bump()` and prints `result 1 3 3`. Native refuses the conversion from an optional object to an object. Preserve the required field's type inside the present branch.

[Moves, destruction and temporary values](../todo.md#Moves,%20destruction%20and%20temporary%20values)

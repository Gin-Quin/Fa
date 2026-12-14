---
status: backlog
priority: Non classée
area: Ownership
tags:
  - collections
  - types
  - ownership
---

# Preserve borrowed optional lookup owners

**Preserve the owner of a borrowed optional lookup passed to a function.**
In [borrowed-argument.foreign.fa](../reviews/repros/safety5-nested/borrowed-argument.foreign.fa), native prints `drop 10` before `end` and again when the array goes out of scope. Bun releases it once after `end`. The argument of `read` borrows the element.

[Moves, destruction and temporary values](../todo.md#Moves,%20destruction%20and%20temporary%20values)

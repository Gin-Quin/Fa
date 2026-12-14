---
status: backlog
priority: Non classée
area: Ownership
tags:
  - native
  - collections
  - codegen
  - ownership
---

# Lower repeated inline array lookups on native

**Lower a second lookup in an inline array on native.**
In [inline.foreign.fa](../reviews/repros/safety5-nested/inline.foreign.fa), Bun prints `read 9` then `drop 9`. Native refuses the inner lookup of an `InlineArray`.

[Moves, destruction and temporary values](../todo.md#Moves,%20destruction%20and%20temporary%20values)

---
status: backlog
priority: Non classée
area: Generics
tags:
  - ownership
  - patterns
  - generics
ids:
- E3g
---

# Move fresh when bindings at last use

A `when` binding of a fresh subject stored (`when make() is { Some as value => [value.item] }`) is a share, so counted (`design/reviews/repros/generic-copies/when-fresh.fa`): the transfer of a binding of an owned subject should be a move at its last use. A call through a generic function type with a type that can't be copied is refused even when the function given only reads (`design/reviews/repros/generic-copies/function-type-reader.foreign.fa`, decided by the lead: a generic function type promises nothing about copies).

[Generic follow-ups](../todo.md#Generic%20follow-ups)

---
status: backlog
priority: Non classée
area: Generics
tags:
  - ownership
  - generics
ids:
- E3g
---

# Use a worklist for generic copy constraints

The fixpoint of `finish_copied_params` is quadratic in the length of a chain of generic calls (review: 6,000 functions 120 → 420 ms): a worklist from parameter to bindings makes it linear; the message is chosen by the owner's name (`"this function type"`, `#generics`): a flag on the parameter would be sturdier.

[Generic follow-ups](../todo.md#Generic%20follow-ups)

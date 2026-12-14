---
status: backlog
priority: Non classée
area: Ownership
tags:
  - native
  - types
  - patterns
  - ownership
---

# Move fields out of narrowed optionals on native

**Natively, a field can't be moved out of a narrowed optional local.**
`let narrowed = wrap(2)` (`Wrapper?`), `if narrowed is not none { all.push(narrowed.inner) }`: Bun runs it, native refuses it ("a resource moved out of this place is not supported by the native backend yet", `ownership.rs`, `give_up_place`), while the field of a local that is not optional moves. Program: `design/reviews/repros/native-narrowed-move/review-1/narrowed-field-move.foreign.fa`.

[Moves, destruction and temporary values](../todo.md#Moves,%20destruction%20and%20temporary%20values)

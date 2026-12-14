---
status: backlog
priority: Non classée
area: Reactivity
tags:
  - references
  - reactivity
---

# Notify writes through exported mutating aliases

**A `state` value given to another file's exported alias of a mutating function notifies nothing, on every engine.**
`grow.fa` declares `push` (`mutates items`) and `export function = push`; `main.fa` gives it a `state` array watched by a `watch`: Bun and native print `list 1 / list 4 / 4`, the base too, instead of `list 1 / list 2 / list 4 / 4` (the same alias in one file notifies). Probably `external_places` and `given_by_other_files` (`check/reactivity.rs`) keyed on the alias's declaration, which has no `FnInfo` and so is no receiver. Program: `design/reviews/repros/js-reactive-receivers/alias/main.fa`.

[Closures and references across modules](../todo.md#Closures%20and%20references%20across%20modules)

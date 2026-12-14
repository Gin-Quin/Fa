---
status: backlog
priority: Non classée
area: Ownership
tags:
  - javascript
  - concurrency
  - ownership
---

# Release resources after temporary access on Bun

Leaks on Bun: `makeBox(5).resource.describe()`, `when makeBox(6).resource is`, `(make(14), 1)[1]`, `let { count } = makeBox(11)`, a `Map`'s `map` result read through `.size` (`temporary_access` accepts `Array#length` and `Array#capacity` only; `design/reviews/repros/js-temporary-fact/review-2/map-forms.foreign.fa`) (`async-await`, `optional-field-moves`, `access-forms`, `conditions-and-returns`). `show(if flag { a } else { b })`, which natively destroyed the local read through the conditional twice, is refused since conditional-argument-value (`MEM003`: `conditional-locals.foreign.fa`); `console.log("if", if show(make(30)) > 0 { show(make(31)) } else { 0 })` is refused ("printing a value of type `Void`"). Review cases in `design/reviews/repros/js-temporary-fact/review-1/`.

[Moves, destruction and temporary values](../todo.md#Moves,%20destruction%20and%20temporary%20values)

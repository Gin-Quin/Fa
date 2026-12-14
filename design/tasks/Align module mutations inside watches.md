---
status: backlog
priority: Non classée
area: Reactivity
tags:
  - ownership
  - reactivity
---

# Align module mutations inside watches

**A `watch` block that changes a module-level `mutable` value differs between engines.**
`mutable runs = 0`, `watch { let length = numbers.length; runs += 1 }`, a push and a wait, then `console.log("{runs}")`: Bun stops with `TypeError: "runs$copy" is a constant`, native prints `0` (the block wrote a copy). Either the block writes the module value on both, or `fa check` refuses the write. Program: `design/reviews/repros/created-element-notifies/review-1/watch-mutates-module-value.fa`.

[Reactive reads and subscriptions](../todo.md#Reactive%20reads%20and%20subscriptions)

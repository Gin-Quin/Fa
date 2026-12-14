---
status: backlog
priority: Non classée
area: Reactivity
tags:
  - native
  - calls
  - reactivity
---

# Track variadic loop element writes on native

**Natively, a `derived` value over a loop element of a variadic `mutates` parameter doesn't follow the element's writes.** `design/reviews/repros/state-field-source-release/mutated-variadic.fa`: Bun prints `size 1`, `size 2`, `size 2`, `size 3`; native `size 1`, `size 1`, `size 2`, `size 2` (Valgrind clean), with one argument too.

[Reactive reads and subscriptions](../todo.md#Reactive%20reads%20and%20subscriptions)

---
status: backlog
priority: Non classée
area: Reactivity
tags:
  - javascript
  - concurrency
  - calls
  - reactivity
  - cancellation
---

# Run awaited variadic watches before cancellation on Bun

**On Bun, a `watch` block of an awaited variadic callee misses its first run when the caller's task is cancelled.** Bun prints `each cleanup 1`, `end` without `each 2`; native and wasm print `each 2`, `each cleanup 1`, `end`; the base's Bun as the branch's. Program: `design/reviews/repros/native-scope-frees-reactive/cancel-awaited-variadic.fa`.

[Reactive reads and subscriptions](../todo.md#Reactive%20reads%20and%20subscriptions)

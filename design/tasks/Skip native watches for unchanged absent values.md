---
status: backlog
priority: Non classée
area: Reactivity
tags:
  - native
  - types
  - reactivity
---

# Skip native watches for unchanged absent values

**Natively, a `watch` runs again when a `derived` optional it reads is computed again to `none`.**
Bun runs the blocks once; native, wasm and native-freestanding run them again at each change of what the value reads. Likely the comparison of the old and the new value in the compute function of `derived` (`lower/reactivity.rs`, `values_equal_any`). Program: `design/reviews/repros/native-derived-optional-text/review-1/watch-rerun-unchanged-derived.fa`.

[Reactive calls and aliasing](../todo.md#Reactive%20calls%20and%20aliasing)

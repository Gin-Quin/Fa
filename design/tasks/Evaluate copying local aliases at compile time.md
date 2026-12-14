---
status: backlog
priority: Non classée
area: Calls
tags:
  - interpreter
  - ownership
  - codegen
  - calls
---

# Evaluate copying local aliases at compile time

**At compile time, a helper calling an alias of a copying local function reads its captures at the call.**
`mutable count = 10; function read = () => count; function alias = read; function helper = () => alias(); count = 20; helper() + alias()` gives `30` through `static result = @run()`, every runtime engine `20`. `reached_closures` (`comptime/lower.rs`) follows only declarations with their own `FnInfo`; native follows aliases (`aliased_function`, `lower/closures.rs`): follow them there too, keeping the original closure (`design/reviews/repros/comptime-closures-map/review-1/alias.fa`).

[Calls, callbacks and generic lifetimes](../todo.md#Calls,%20callbacks%20and%20generic%20lifetimes)

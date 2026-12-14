---
status: todo
priority: P5
area: Effects
tags:
  - calls
  - effects
---

# Track module arguments per callback

**Distinguish which callback receives a module-level `let`.** The call summary pools the values lent to all callbacks. In `design/reviews/repros/safety3-callbacks/two-callbacks.fa` the first callback only reads `shared` and the second changes a fresh array. The checker conservatively refuses the second write with `EFF007`. Preserve the callback position through forwarding and imported calls.

[Flow checks and effect paths](../todo.md#Flow%20checks%20and%20effect%20paths)

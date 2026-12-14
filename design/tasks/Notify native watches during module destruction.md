---
status: backlog
priority: Non classée
area: Reactivity
tags:
  - native
  - ownership
  - types
  - reactivity
---

# Notify native watches during module destruction

**Natively, a write a module value's `destroy` makes to a `state` field a module `watch` reads runs no watch.**
`design/reviews/repros/state-field-source-release/destroy-writes-watched.foreign.fa`: Bun prints `count 1`, `end 1`, `destroy wrote 11`, `count 11`; native (as before state-field-source-in-object) stops after `destroy wrote 11`: the pending `watch` blocks are flushed before the module's drops, and a flush after them would run blocks over dropped module values. Decide which engine is right (a `watch` running during the program's end), then align the other.

[Reactive reads and subscriptions](../todo.md#Reactive%20reads%20and%20subscriptions)

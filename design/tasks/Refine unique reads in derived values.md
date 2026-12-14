---
status: backlog
priority: Non classée
area: Reactivity
tags:
  - ownership
  - checks
  - types
  - reactivity
---

# Refine unique reads in derived values

**`REA002` refuses a unique value a `derived` value reads only for its `state` fields (false refusal; found by the review of observer-parameter-copy, 2026-12-10).**
`type Handle = { state value: Integer, destroy }`, `derived double = handle.value * 2` over a `mutates handle` parameter or a `mutable` local: refused, though a write of a `state` field is a change the value follows and the decision says such a read needs no copy. `unique_mutable_local` (`check/reactivity.rs`) could skip a symbol read only for its reactive fields (native's `referred` in `observer_captures`). Program: `design/reviews/repros/observer-parameter-copy/unique-state-field.foreign.fa`.

[Closures and references across modules](../todo.md#Closures%20and%20references%20across%20modules)

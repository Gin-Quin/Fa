---
status: backlog
priority: Non classée
area: Reactivity
tags:
  - closures
  - reactivity
---

# Share capture facts for closures and observers

**The engines find the captures of closures and observers themselves (code smell, pre-existing).**
`find_captures` (`lower/closures.rs`), `observer_captures` (`lower/reactivity.rs`) and `closure_captures` (`codegen-js/src/generate/reactivity.rs`) walk the body again instead of reading `FnInfo::captures`; reactivity-fixes-2 had to teach two of them that a reference to a `state` value captures its source (`reactive_values_at`).

[Reactive reads and subscriptions](../todo.md#Reactive%20reads%20and%20subscriptions)

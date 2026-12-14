---
status: backlog
priority: Non classée
area: Reactivity
tags:
  - ownership
  - references
  - javascript
  - reactivity
---

# Align copy semantics for mutating parameter aliases

**A default or a `let` naming a `mutates` parameter is shared on JavaScript, copied natively.**
`twice = (first: Array<String>, second: Array<String> = first): Integer mutates first` clears `first`, then returns `second.length`: Bun `0`, native `2` (`design/reviews/repros/js-argument-copies/parameter-default.fa`); the same with `let second = first` (`design/reviews/repros/js-argument-copies/parameter-let.fa`). `transfer` (`lower/copies.rs`) asks `is_mutable_root`, and `is_mutable_place` doesn't count a parameter declared `mutates` (`is_mutated_param` exists beside it): JavaScript shares. The fix changes every engine's copy decisions: its own task.

[Reactive calls and aliasing](../todo.md#Reactive%20calls%20and%20aliasing)

---
status: todo
priority: P1
milestone: alpha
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

[A mutating receiver](../reviews/repros/alpha-transport/receiver-range.fa) saves a field with `let old = self.value` before assigning another range. On `0d4542476` Bun and Node print the new range `3..=4` through the old binding. Native O0 and O3 print the original `1..2`. This example has no union or worker. Preserve a value bound before the write, including through a field or an ordinary parameter. Keep mutations visible through real references.

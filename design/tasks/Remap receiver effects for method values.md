---
status: backlog
priority: Non classée
area: Effects
tags:
  - calls
  - types
  - effects
---

# Remap receiver effects for method values

**A method read as a value keeps the positions of its effects with `self` (pre-existing on `3e82f7b9`; found by `function-type-effect-paths`, 2026-12-06).**
`let change = tool.change` with `function change = (self, first: Leaf, second: Leaf) mutates first.text`, then `change(a, b)`, is accepted although a `use kept = try a.text[0]` held across the call should be `REF001`: the type of the member (`bound_method_type`, `check/objects.rs`) drops the receiver from the parameters but keeps the effects' positions, which count `self`, so a call through the value reads `mutates first.text` as the second argument's. A method value fitted to a function type, and a method a structural type requires, are read without the receiver since this task (`effects::without_receiver`); the root fix is to give the bound type the positions without `self` and let a direct method call (which inserts the receiver as argument 0, `check/calls.rs`) read the declaration's. Program: `design/reviews/repros/function-type-effect-paths/method-value-receiver-position.fa`.

[Flow checks and effect paths](../todo.md#Flow%20checks%20and%20effect%20paths)

---
status: todo
priority: P5
area: Effects
tags:
  - checks
  - effects
  - recursion
---

# Refresh recursive function value effects

**A function of a cycle given or named as a value keeps the effects of its first walk (unsound, pre-existing; cycle-effects review 1, 2026-12-10; `check/expr.rs` `check_name`).**
The type of a name is memoized at its first walk, when a function of a recursion cycle that infers its effects has none yet; only a direct call reads the callee's current type (`apply_call_effects`). `let back = evenC` then `back(count)` in `oddC` is accepted without `EFF001`, and `apply(evenB, count)` with a parameter `(count: Integer) => Integer` stores a function that mutates `total` in a type that doesn't declare it (`E-TYPE-1` outside a cycle) (`design/reviews/repros/cycle-effects/review-1/f1-function-value.fa`). Reading the symbol's current type where a function's name is typed would cover calls and values.

[Ownership, explicit copies, Set and with](../todo.md#Ownership,%20explicit%20copies,%20Set%20and%20with)

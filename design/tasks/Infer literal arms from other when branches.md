---
status: backlog
priority: Non classée
area: Unions
tags:
  - types
  - checks
  - patterns
  - unions
---

# Infer literal arms from other when branches

**A literal arm of a `when` doesn't take the type of the other arms.**
`documentation/control-flow/conditionals.md` says a `when` follows the rules of `if`, whose literal branch adapts to the other branches; `let w = when count is { 0 => half, else => 0.25 }` (`half: Float32`) is `E-IF-2`, while the same `if` is accepted (`design/reviews/repros/conditional-typed-by-its-sides/when-literal-arm.fa`). Fix: `check_when` gives a literal arm the widened type of the arms checked before it, as `check_if`'s hint does.

[Unions and patterns](../todo.md#Unions%20and%20patterns)

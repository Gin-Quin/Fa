---
status: backlog
priority: Non classée
area: Effects
tags:
  - types
  - references
  - effects
---

# Support module and receiver paths in function types

**`invalidates`, `requires` and paths from a module-level value or `self` in a function type (found by `function-type-effect-paths`, 2026-12-06).**
`type Drop = (items: Array<Item>) => Void invalidates items[..]` and `(…) => Void mutates registry` are `AN001`, so a function declaring them can't be stored in any function type (`adversarial/req-06.fa` is pending on `requires`). The page settles their meaning (effects of a function type have the grammar of a declaration): read them with `declared_effects` as the `mutates` paths are (`function_type_expr_in_scope`, `check/type_expr.rs`); the fit (`uncovered_effect`) already handles `invalidates`. Until then a stored lambda that writes a module-level value declares it on itself (`() mutates counter => …`, `stored-lambda-effects`).

[Flow checks and effect paths](../todo.md#Flow%20checks%20and%20effect%20paths)

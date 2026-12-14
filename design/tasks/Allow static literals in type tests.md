---
status: backlog
priority: Non classée
area: Patterns
tags:
  - types
  - checks
  - patterns
---

# Allow static literals in type tests

**`x is <static>` refused for every literal type (nan-pattern, 2026-12-03; pre-existing).**
`static greeting = "hi"` then `text is greeting` (a `String`) is `E-CMP-7` "a `String` is never a `"hi"`"; the same for a static Integer, Boolean or Float (`value is zero`). `when` accepts the same pattern, and `is` accepts the alternatives `zero | half` and the literal `0.0`. `type_level_verdict` (`check/narrowing.rs`) is reached from `check/ops.rs` (the `_` arm of the `is` patterns) with the literal type, and `satisfies(String, "hi")` is false: test a literal type like a literal (`equality_types`). The engines compare it with `==` already (`static-patterns.fa`).

[Patterns, native collections and arithmetic](../todo.md#Patterns,%20native%20collections%20and%20arithmetic)

---
status: backlog
priority: Non classée
area: Patterns
tags:
  - codegen
  - patterns
---

# Compile annotated static patterns

**An annotated static used as a pattern does not compile.**
`static notANumber: Float = 0.0 / 0.0` then `when value is { notANumber => … }` passes `fa check`, then JavaScript stops with `AN001` ("the checked when has an invalid decision list"), native says the `when` is unsupported, and `@` refuses it: the annotation gives the pattern the type `Float`, not a literal type, so `lower::when::add_tests` finds neither a literal type nor a type pattern. Give a static pattern its value (the checker has it: `module_constants`) as a literal type, or refuse it with a diagnostic. Reproduction: `design/reviews/repros/nan-pattern/review-1/annotated-static-runtime.fa` (expected `3 2 3`).

[Patterns, native collections and arithmetic](../todo.md#Patterns,%20native%20collections%20and%20arithmetic)

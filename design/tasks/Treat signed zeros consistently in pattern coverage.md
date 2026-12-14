---
status: backlog
priority: Non classée
area: Patterns
tags:
  - checks
  - patterns
---

# Treat signed zeros consistently in pattern coverage

**A `0.0` pattern doesn't cover `-0.0` in a `when`'s exhaustiveness.**
Over `type BothZeros = zero | negativeZero` (statics `0.0` and `-0.0`), `when value is { zero => 1 }` is `E-WHEN-1` ("doesn't handle `-0.0`"), though `0.0 == -0.0` and every engine matches both (with an `else`, `1 1 1` everywhere). `when_missing` (`check/patterns.rs`) covers by `satisfies`, type identity; coverage between float literal types should be `==` (the `NaN` half is done: `note_covered` records nothing for a `NaN`). Reproduction: `design/reviews/repros/nan-pattern/review-3/zero-exhaustive.fa` (expected `1 1 1`); test both sign orders.

[Patterns, native collections and arithmetic](../todo.md#Patterns,%20native%20collections%20and%20arithmetic)

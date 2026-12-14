---
status: backlog
priority: Non classée
area: Types
tags:
  - patterns
  - types
---

# Narrow optional integers in literal patterns

**`is` with an integer literal doesn't narrow an optional.**
`maybe: Integer?`, `if maybe is 42 { let known: Integer = maybe }`: `E-OPT-1`, though `maybe == 42` narrows `maybe` to `42` since literal-comparison-reference (`check/ops.rs`, `equality_condition`); `is` narrows only a text local to a string literal (`narrow_to_text_literal`). Program: `design/reviews/repros/literal-comparison-reference/is-integer-literal.fa`.

[Narrowing, field order and test coverage](../todo.md#Narrowing,%20field%20order%20and%20test%20coverage)

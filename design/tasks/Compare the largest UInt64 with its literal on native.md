---
status: backlog
priority: Non classée
area: Types
tags:
  - native
  - types
---

# Compare the largest UInt64 with its literal on native

**Natively, the largest `UInt64` is not equal to its literal.** `let top: UInt64 = 18446744073709551615`: `top == 18446744073709551615` and the same through a `UInt64?` print `false` natively (`fa run --target=native`), expected `true` (on JavaScript the literal is `E-NUM-19`). Program: `design/reviews/repros/literal-comparison-reference/uint64-top.fa`.

[Narrowing, field order and test coverage](../todo.md#Narrowing,%20field%20order%20and%20test%20coverage)

---
status: done
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-1, numbers, errors, lowering]
ids: ["16"]
depends-on: ["[[Define Error and the built-in error types]]"]
---

# Handle failing integer operations and conversions

Connect integer `//`, `%%`, `**` and [narrowing conversions](../../documentation/values/numbers.md#conversions) to typed failures. Keep a single evaluation of each operand, in source order.

## Acceptance

- For each operation cover a proof of safety, a certain error and an unknown bound. Only the unknown case needs a runtime test.
- Check `DivisionByZero` and `ArithmeticError` through both `try` and `catch`. Compare the generated IR with the existing proven operations and distinguish failures from overflow stops.

## Result

`db48a43a2` · `081bacf5f`

Only uncertain inputs produce [runtime tests](../../packages/lowering/tests/programs/guarded_arithmetic.ir). Both engines preserve operand order. A certain invalid operand or conversion remains a diagnostic. An uncovered operation suggests a proof or a handler.

---
status: backlog
priority: Non classée
area: Types
tags:
  - patterns
  - references
  - native
  - types
---

# Narrow optional sized integers to literal values

**An optional sized integer compared with a literal is narrowed to its payload, not to the literal (literal-comparison-reference, 2026-12-10).**
`documentation/control-flow/conditionals.md` says "an optional compared with a literal is narrowed to that literal"; `Int32? == 7` and `Int8? == 7` give `Int32` and `Int8` (present, so `REF022` accepts), because natively an optional read as a literal of another representation than its payload's has no conversion (the review's crash). Narrow to the literal once the native lowering converts it ([original narrowing decision](../archive/decisions-2026-12-13.md#an-optional-compared-with-a-literal-is-that-literal-literal-comparison-reference-wave-l-2026-12-10)).

[Narrowing, field order and test coverage](../todo.md#Narrowing,%20field%20order%20and%20test%20coverage)

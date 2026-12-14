---
status: backlog
priority: Non classée
area: Runtime
tags:
  - types
  - interpreter
  - codegen
  - runtime
---

# Distinguish integer runtime kinds at compile time

**At compile time, `is` doesn't tell two integers of different JavaScript kinds apart.**
A `Fields` type of at most 32 flags is a `Number`, an `Int64` or a `Fields` type of more than 32 flags a `BigInt`: `Int64 | Permissions` and `Small | Big` are accepted, Bun tells the members apart, but at compile time both are a `Value::Integer` and each test accepts the other member's value (`true true` in the `static` lines). The interpreter's integers would carry their JavaScript kind. Programs: `design/reviews/repros/comptime-is-kinds/int64-and-fields.fa`, `design/reviews/repros/comptime-is-kinds/two-fields.fa`.

[Runtime type tests and printing](../todo.md#Runtime%20type%20tests%20and%20printing)

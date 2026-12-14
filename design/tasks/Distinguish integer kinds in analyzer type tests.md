---
status: backlog
priority: Non classée
area: Types
tags:
  - checks
  - javascript
  - native
  - types
---

# Distinguish integer kinds in analyzer type tests

**The analyzer says `is` is always true between two integer kinds JavaScript tells apart.**
`Integer | Int64`: `value is Integer` and `value is Int64` are both "always true" (`W-CMP-1`); `Int32 | Int64`: "an `Int32 | Int64` is always an `Int64`". Every engine answers by the member (Bun and natively, since native-integer-kinds-union: `1 false true` for an `Int64`): the warning orders integer types by interval where the unions page separates a number from a big integer. Programs: `design/reviews/repros/native-integer-kinds-union/integer-and-int64.fa`, `design/reviews/repros/native-integer-kinds-union/int32-int64.fa`.

**`W-CMP-1` reports both `is Int64` and `is Integer` always true on `Integer | Int64`.** The run prints `true false` (`design/reviews/repros/architect-union-boxing/n3.fa`).

[Narrowing, field order and test coverage](../todo.md#Narrowing,%20field%20order%20and%20test%20coverage)

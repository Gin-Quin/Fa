---
status: backlog
priority: Non classée
area: Unions
tags:
  - native
  - types
  - patterns
  - unions
---

# Match integer patterns in native unions

**Integer patterns in unions.**
Native and wasm miss `5` in an `Int32 | String` holding that number. Use the actual member for both `when` and `is`. Expect `five other` and `true true true` in `design/reviews/repros/native-union-one-path-3c/pattern-int32.fa` and `design/reviews/repros/is-literal-pattern/is-int32-union.fa`. Cover `Int8` equality too.

[Unions and patterns](../todo.md#Unions%20and%20patterns)

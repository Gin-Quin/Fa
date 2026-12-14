---
status: backlog
priority: Non classée
area: Unions
tags:
  - types
  - unions
  - native
  - javascript
---

# Align Int64 equality and literal matching

**Int64 equality and matching.** For `Int64(5)` inside a union, `c == 5` and `c is 5` should both succeed. Bun prints `false true` and native and wasm print `true false`. Also compare against an `Int32` variable. See `design/reviews/repros/native-union-one-path-3c/int64-literal.fa`.

[Unions and patterns](../todo.md#Unions%20and%20patterns)

---
status: backlog
priority: Non classée
area: Unions
tags:
  - native
  - types
  - generics
  - unions
---

# Store optional type arguments in native unions

**Natively, a type parameter bound to an optional and stored into `T | String` is refused.**
`function wrap = <T>(value: T): T | String => value`, `wrap<Integer?>(4)`: Bun `is Integer` true; native refuses "storing this value in a union" (the record names `T`, whose binding is a union: the backend ignores such a record) (`design/reviews/repros/native-union-member/generic-optional.fa`). The member is the item of `Integer | none | String` the value's runtime kind gives.

[Unions and patterns](../todo.md#Unions%20and%20patterns)

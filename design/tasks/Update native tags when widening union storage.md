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

# Update native tags when widening union storage

**Natively, a union widened into a union whose member has a wider storage keeps the narrower tag.**
`let small: Int8 | String = 5`, `let wide: Integer | String = small`: native `wide is Integer` and `wide == 5` false, Bun true; the same through a function result and for `Float32 | String` into `Float | String` (`design/reviews/repros/native-union-member/p10-widen.fa`). The union-to-union path copies the box with its tag; the conversion of a union into another union whose member has another representation is missing (for `native-union-one-path`, or the union conversion).

[Unions and patterns](../todo.md#Unions%20and%20patterns)

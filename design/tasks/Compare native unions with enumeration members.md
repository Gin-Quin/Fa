---
status: backlog
priority: Non classée
area: Unions
tags:
  - native
  - types
  - checks
  - unions
---

# Compare native unions with enumeration members

**Natively, a union compared with an enumeration member is refused.**
`let y: Color | Boolean | String = Color.green`, then `y == Color.green`: "storing this value in a union" natively, Bun `true` (`design/reviews/repros/native-union-member/p7-compare.fa`): the right operand is boxed without a record (`unions_equal` should box it as the member of the left operand's union, as `native-union-one-path` plans).

[Unions and patterns](../todo.md#Unions%20and%20patterns)

---
status: backlog
priority: Non classée
milestone: beta
area: Unions
tags:
  - native
  - types
  - checks
  - unions
  - generics
---

# Box optional values in wider native unions

For an optional stored in a wider union, select the member represented by its current value. An absent value uses the `None` member and a present value uses the inner type. Check both field reads and generic substitution.

**Natively, an optional field read through a union of objects is refused.**
`A { value: Integer? }`, `B { value: String }` read as `item.value` (`Integer | None | String`): "storing this value in a union is not supported by the native backend yet" (`union_fields.rs`: the field is boxed as one member; an optional needs `none` as `None`, else its inner value as the inner type). Program: `design/reviews/repros/native-union-one-path-3b/field-optional.fa`.

**Natively, a type parameter bound to an optional and stored into `T | String` is refused.**
`function wrap = <T>(value: T): T | String => value`, `wrap<Integer?>(4)`: Bun `is Integer` true; native refuses "storing this value in a union" (the record names `T`, whose binding is a union: the backend ignores such a record) (`design/reviews/repros/native-union-member/generic-optional.fa`). The member is the item of `Integer | none | String` the value's runtime kind gives.

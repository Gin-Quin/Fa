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

# Read optional fields through native record unions

**Natively, an optional field read through a union of objects is refused.**
`A { value: Integer? }`, `B { value: String }` read as `item.value` (`Integer | None | String`): "storing this value in a union is not supported by the native backend yet" (`union_fields.rs`: the field is boxed as one member; an optional needs `none` as `None`, else its inner value as the inner type). Program: `design/reviews/repros/native-union-one-path-3b/field-optional.fa`.

[Unions and patterns](../todo.md#Unions%20and%20patterns)

---
status: backlog
priority: Non classée
area: Types
tags:
  - unions
  - javascript
  - native
  - types
---

# Preserve declaration order for equal record shapes

**Two declared types of one shape share their printed order through a union box.**
`type First = { x: Integer, label: String }` and `type Second = { label: String, x: Integer }`, each boxed in `Permissions | First` and `Permissions | Second`: Bun prints both `label` first, native both `x` first since field-order-fact (both `label` first before; one shape, one runtime tag; natively `field_order` reads the order recorded first for the shape). The box would carry the declared type's identity, or printing would read the static member type at the place. Programs: `design/reviews/repros/native-boxed-object-print/same-shape-order.fa`; `same-shape-anonymous.fa` there: an anonymous member `{ label: String, x: Integer }` of the shape of a declared `Point = { x, label }` prints `label` first on Bun (construction order), `x` first natively since this task, while Bun prints a plain literal of that shape in `Point`'s order: which engine is wrong is decided here. **Folded into O34c (decided by Fable, "The printed order of an object's fields is a fact of the type store"):** a union box carries no identity; `First`, `Second` and the anonymous type are one `TypeId`, so they keep one order per shape until O34c (its own architect question first; the leaning: the field order part of an object type's identity).

[Narrowing, field order and test coverage](../todo.md#Narrowing,%20field%20order%20and%20test%20coverage)

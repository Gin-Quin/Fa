---
status: backlog
priority: Non classée
area: References
tags:
  - types
  - collections
  - references
---

# Allow reuse between optional slots and required lookups

**Allow `reuse` between an optional slot and a lookup of a non-optional element.** In `design/reviews/repros/safety3-aliases/field-lookup.fa` both references have type `Child?`. A native address can point to the whole optional or to a child alone. Reading one as the other led to invalid reads in both directions. The checker now refuses this switch with `REF006`. Preserve the layout through reseating and immutable aliases so the program prints `5 8`, `8 5`, `true`.

[3. Completeness](../todo.md#3.%20Completeness)

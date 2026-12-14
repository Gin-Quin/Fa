---
status: backlog
priority: Non classée
area: References
tags:
  - collections
  - types
  - references
---

# Protect set element fields through reference parameters

**A field of a set element written through a reference parameter.**
`function inSet = (values: Set<Item>, item: Item in values) mutates values => { item.count = 5 }` is accepted, where `for item in values { item.count = 5 }` is `E-DECL-3` ("an element of a set: it can't be modified"): the element's hash changes under the set. `report_readonly_element` asks `readonly_place` of the parameter's owner place, which does not see the set. Program: `design/reviews/repros/captured-reference-parameter/set-element-parameter-write.fa`.

[References held across operations](../todo.md#References%20held%20across%20operations)

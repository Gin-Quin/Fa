---
status: backlog
priority: Non classée
area: Generics
tags:
  - types
  - generics
ids:
- WP2
---

# Preserve reflection metadata in generic functions

Generic function bodies still freeze @typeToSchema before instantiation: Array<Item> reflects Item as Never, and an InlineArray capacity parameter becomes none. Carry reflection metadata through those erased calls; repros: design/reviews/repros/inline-array/schema-generic-function.fa, design/reviews/repros/inline-array/schema-generic-function-array-control.fa.

[3. Completeness](../todo.md#3.%20Completeness)

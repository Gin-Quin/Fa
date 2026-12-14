---
status: backlog
priority: Non classée
area: Coverage
tags:
  - collections
  - tests
  - coverage
---

# Handle mutable namespace collections

**Namespaces with a `mutable` collection.**
Bun throws at startup (`store$numbers` undefined, an initialization order of namespace members, [program](../reviews/repros/module-references/h08-namespace.fa) without its function); native can't type `store.first` read in a function ("values of type `Unknown`", [program](../reviews/repros/module-references/h09-namespace-outside.fa), now refused by `REF023` but the same holds for any namespace member read through the namespace).

[3. Completeness](../todo.md#3.%20Completeness)

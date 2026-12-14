---
status: backlog
priority: Non classée
area: Ownership
tags:
  - tests
  - checks
  - ownership
ids:
- M2
---

# Migrate value semantics tests to explicit copies

**The value-semantics corpus once `MEM004` is enforced (M2, 2026-11-25).**
The cases of `packages/analyzer/tests/cases/value-semantics/` store structures whose source is read later, without `copy`, and print the value semantics of the implicit copy the trunk makes. When M8 reports `MEM004` (a hint, then an error with M12), give the table generator (`packages/analyzer/tests/value_semantics_table.rs`) both forms: the store without `copy` expects `MEM004`, the store with `copy` keeps the `-- prints:`; migrate the repros and the ported `ownership-*.fa` cases the same way (M9 to M11).

[Ownership, explicit copies, Set and with](../todo.md#Ownership,%20explicit%20copies,%20Set%20and%20with)

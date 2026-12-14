---
status: backlog
priority: Non classée
area: Types
tags:
  - references
  - types
---

# Invalidate field order after edits

**A long-lived session keeps two field orders after an edit reorders them (follow-up of field-order-readers, 2026-12-11).**
Since field-order-readers, `Program::update` (the language server, `fa develop`) follows a reorder of a type declared in the edited file and of an exported type (a declaration's `record_field_order` replaces the view's order, so the new version of a file replaces its own; an exported type's order is in `Interface::hash`; tests `an_edit_reordering_a_declaration_reorders_*` and `an_edit_of_another_declaration_of_one_shape_keeps_its_order` of `program.rs`). Two cases still keep the first order: an instance of a reordered generic type (`substitute` copies the order only to a type without one, while the declaration's own order is replaced), and a type that is not exported but reaches other files through an exported function's signature (its order is not in the interface hash: the readers are not analyzed again). Either the session keeps the orders by declaring module, or the order becomes part of the type's identity (O34c's leaning).

[Narrowing, field order and test coverage](../todo.md#Narrowing,%20field%20order%20and%20test%20coverage)

---
status: backlog
priority: Non classée
area: Types
tags:
  - interpreter
  - codegen
  - types
---

# Preserve Pick and Omit field order at compile time

**At compile time, a `Pick` or `Omit` value keeps its fields in the shape's order.**
`"{Omit<Box, { depth }> { label = "omitted", width = 1 }}"` with `Box = { width, label, depth }`: every engine prints `width` first at run time (`inline_field_orders`), the same text computed by `static` prints `label` first: construction (`object_declaration`, `check/objects.rs`) orders by the declared order only, not by the inline orders of the anonymous tier. Program: `design/reviews/repros/field-order-readers/omit-compile-time.fa`. Likewise `DeepKeys` of another file's type lists a nested anonymous field's keys in name order (`inner: { zeta, alpha }`: `inner.alpha` first on Bun; declared in the same file, `inner.zeta` first): its written order stays in the declaring file's `key_sets.field_orders` (review 1 of field-order-readers; `design/reviews/repros/field-order-readers/nested-deep-keys/main.fa`). With O34c (the anonymous tiers).

[Narrowing, field order and test coverage](../todo.md#Narrowing,%20field%20order%20and%20test%20coverage)

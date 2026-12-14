---
status: backlog
priority: Non classée
area: References
tags:
  - ownership
  - references
---

# Classify copies by actual storage

**A `copy` is recognized by its syntax as a store (operands-held-by-default review, 2026-11-26).** `do { copy rows[0] }` as an earlier operand is still held (refused, as on the trunk): the fact "a fresh value designates nothing" should come from the origins of the evaluated value, not from the `View::Copy` of the operand.

[References held across operations](../todo.md#References%20held%20across%20operations)

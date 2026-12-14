---
status: backlog
priority: Non classée
area: References
tags:
  - checks
  - references
---

# Cover composition and partial application in held operands

**Composition and partial application have no row in the held-operand table (operands-held-by-default, 2026-11-26).** `f >> g` and `f(a, ?)` take function values and arguments evaluated before the function is built; `held_operands.rs` lists them in `WITHOUT_ROW`: decide whether their operands are stored or read, and add their rows.

[References held across operations](../todo.md#References%20held%20across%20operations)

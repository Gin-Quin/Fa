---
status: backlog
priority: Non classée
area: References
tags:
  - native
  - references
---

# Retain native function operands across evaluation

**A function value is not retained natively when it is evaluated (operands-held-by-default review, 2026-11-26).**
`apply(actions[0], replaceFirst(actions))`, where `replaceFirst` deletes the element, reads a freed closure natively with the leak check (segmentation fault at -O0, garbage at -O3; `design/reviews/repros/operands-held-by-default/closure-argument.fa`); the analyzer now refuses it (`REF013`). When the native lowering retains a closure read as an operand, a leak-check run at -O0 and -O3 lets `Function` join `is_loaded`.

[References held across operations](../todo.md#References%20held%20across%20operations)

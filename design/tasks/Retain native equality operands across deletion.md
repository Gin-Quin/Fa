---
status: backlog
priority: Non classée
area: References
tags:
  - native
  - references
---

# Retain native equality operands across deletion

**Natively, `==` and `!=` on an element a later operand deletes crash.**
`round2/equality-copy.fa`, `equality-object.fa` and `inequality-array.fa` end with `segmentation fault at 0x0` on `fa run --target=native` (Bun prints `true`, `true`, `false`). The analyzer now refuses the three (`REF013`); the native crash of the comparison itself is not explained: look for the same read in a program the analyzer accepts.

[References held across operations](../todo.md#References%20held%20across%20operations)

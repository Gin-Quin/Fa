---
status: todo
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, ir, tests]
---

# Define the intermediate representation of level 0

Create `fa-ir` as the [design](../intermediate-representation.md) describes it: the types, the text form with its printer and its parser, and the validator.

The crate is done when printing then parsing any valid program gives the same program, and when each rule of the validator has a test that breaks it.

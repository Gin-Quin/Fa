---
status: done
priority: P3
milestone: alpha
area: Compiler
tags: [compiler, level-1, numbers, percentages, ir]
ids: []
depends-on: ["[[Decide when to support BigInt and Percentage]]"]
---

# Implement percentages

## Acceptance

- Test the literal, postfix expression and explicit constructor. Require explicit conversion to read the fraction as a float.
- Check each arithmetic result type and compare the printed percentage on both engines.

## Result

`7a9879824` · `0a3dcaa72`

[Fractions](../../conformance/level-1/percentages/) keep their percentage type through arithmetic, patterns and printing. An explicit `Float` conversion extracts the fraction.

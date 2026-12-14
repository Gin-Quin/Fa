---
status: backlog
priority: Non classée
milestone: beta
area: Interpreter
tags:
  - compile-time
  - interpreter
  - codegen
  - types
  - patterns
ids:
- WP14
---

# Cover the remaining interpreter constructs

Exercise each remaining construct with a focused compile-time test for [WP14](../reviews/inventory-2026-11-15.md#4-proposed-work-packages-native-first-then-js).

- Assignments
- Compile-time parameters
- Conversions
- Effect and type values
- Imported statics
- Members and receivers
- Patterns and rest
- `when` and `then` expressions

Preserve exact step, heap and depth accounting on the integrated continuation stack. Check the ulimit regression before reopening it.

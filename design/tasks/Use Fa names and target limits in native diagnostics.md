---
status: backlog
priority: Non classée
area: Diagnostics
tags:
  - native
  - checks
  - concurrency
  - diagnostics
ids:
- WP1
---

# Use Fa names and target limits in native diagnostics

**Native completeness task item 3 (not done).** Unsupported messages still use internal names: `packages/codegen-llvm/src/lower/values.rs` formats `converting a value from {from:?} to {to:?}` (`Enum(NominalId(…))`), and every message ends with "is not supported by the native backend yet", including float printing on native-freestanding, a target limit.

[3. Completeness](../todo.md#3.%20Completeness)

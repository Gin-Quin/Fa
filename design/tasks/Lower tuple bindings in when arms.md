---
status: backlog
priority: Non classée
area: Coverage
tags:
  - collections
  - codegen
  - patterns
  - coverage
---

# Lower tuple bindings in when arms

**Tuple bindings of `when` arms in the engines.**
The analyzer accepts and checks `Shape.Segment as (start, end)`; no engine lowers it: compile-time evaluation (`comptime/lower.rs` `bind_as`), JavaScript (`codegen-js/src/generate/when.rs`), LLVM (`lower/patterns.rs` `bind_arm`). The compile-time refusal points at the call of the `static` instead of the binding. Un-pend T-WHEN-4 and `when-tuple-member-binding.fa` when all three run them.

[3. Completeness](../todo.md#3.%20Completeness)

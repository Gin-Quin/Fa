---
status: backlog
priority: Non classée
milestone: next
area: Generics
tags:
  - tests
  - generics
  - recursion
ids:
- WP10
depends-on:
  - "[[Enforce GN030 on generic function values]]"
---

# Convert the polymorphic recursion guard to an invariant

**Review m4 internal guard.** The source-level polymorphic-recursion guard is unreachable under GN030. Convert it to a debug assertion/internal error and move `a_generic_function_type_that_names_itself_is_not_written` from LLVM IR checks into analyzer generics tests. Do not remove the safety invariant without that coverage.

---
status: backlog
priority: Non classée
area: Analyzer
tags:
  - codegen
  - analyzer
---

# Refactor long compiler functions after review

**Review m3 refactoring.** Split the long `readonly_table`, `build_composition_body`, `lower_function_body`, `builtin_call` and `for_items` by responsibility, preserving their tested behavior. See the lead's `trunk-merge-review.md`.

[Compiler costs and remaining ownership cases](../todo.md#Compiler%20costs%20and%20remaining%20ownership%20cases)

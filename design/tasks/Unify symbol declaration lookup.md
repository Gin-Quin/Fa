---
status: backlog
priority: Non classée
milestone: beta
area: Analyzer
tags:
  - analyzer
  - collections
  - functions
  - calls
ids:
- T9
---

# Unify symbol declaration lookup

Use the same declaration lookup when deciding which scope owns a symbol and whether a mutable binding belongs to the module. See [analyzer audit T9](../reviews/analyzer-size-2026-11-25.md).

**A `mutable` declared in a module-level loop or block is module-level for `proved_local` (unknown-code-is-everything, 2026-12-10).** `is_module_level` looks for a function scope only, so the fix "change a copy, then assign it back" works only inside a function (`unknown-code-changed-accepted.fa`); a block's value can't be named by a function declared outside it.

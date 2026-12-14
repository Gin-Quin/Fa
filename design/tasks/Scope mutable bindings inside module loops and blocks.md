---
status: backlog
priority: Non classée
area: Calls
tags:
  - functions
  - calls
---

# Scope mutable bindings inside module loops and blocks

**A `mutable` declared in a module-level loop or block is module-level for `proved_local` (unknown-code-is-everything, 2026-12-10).** `is_module_level` looks for a function scope only, so the fix "change a copy, then assign it back" works only inside a function (`unknown-code-changed-accepted.fa`); a block's value can't be named by a function declared outside it.

[Writable views and variadics](../todo.md#Writable%20views%20and%20variadics)

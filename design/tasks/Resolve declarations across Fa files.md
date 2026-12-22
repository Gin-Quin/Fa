---
status: todo
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-2, modules, contracts, cli]
ids: []
---

# Resolve declarations across Fa files

## Acceptance

Run a single-file contract after moving its predicate and its callee to separate files. Check each definition in its own scope, retain the original file in diagnostics and runtime stops, and reject a missing export. Cover siblings, root folders, transparent groups and the library namespace.

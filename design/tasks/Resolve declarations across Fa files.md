---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-2, modules, contracts, cli]
ids: []
---

# Resolve declarations across Fa files

## Acceptance

Run a single-file contract after moving its predicate and its callee to separate files. Check each definition in its own scope, retain the original file in diagnostics and runtime stops, and reject a missing export. Cover siblings, root folders, transparent groups and the library namespace.

## Result

`388578e01` · `ab261d09d` · `9c7e7504b` · `9c9f253d3`

[Multi-file examples](../../conformance/modules/level-2) cover a contract, a missing export and module scope. [Command tests](../../packages/cli/tests/command.rs) check source paths and transparent groups. [Package tests](../../packages/checker/tests/modules.rs) exercise the public library boundary.

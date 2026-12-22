---
status: todo
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-2, modules, ir, interpreter, javascript]
ids: []
---

# Initialize module values in dependency order

## Acceptance

Allow a function to read module values. Follow dependencies through function calls and defaults, diagnose cycles and initialize reachable values once in a stable order. Preserve the independence of test runs.

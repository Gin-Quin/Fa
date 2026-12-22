---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-2, modules, ir, interpreter, javascript]
ids: []
---

# Initialize module values in dependency order

## Acceptance

Allow a function to read module values. Follow dependencies through function calls and defaults, diagnose cycles and initialize reachable values once in a stable order. Preserve the independence of test runs.

## Result

`33946ddea` · `210ffbd21` · `b25ae4e88` · `29bdc30a8`

The checker follows calls and omitted defaults, orders reachable initializers for each entry or test, and reports cycles. The [IR example](../../packages/lowering/tests/programs/module_values.ir) exposes a live binding. [Multi-file cases](../../conformance/modules/level-2/) exercise file order, unused values, mutable exports, errors and cycles.

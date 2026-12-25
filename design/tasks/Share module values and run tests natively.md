---
status: backlog
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-4, native, modules]
ids: []
depends-on:
  - "[[Call function values natively]]"
---

# Share module values and run tests natively

Give every function access to [module values](../../conformance/ir/level-2/module-values.ir), run the tests of a file and read the arguments of the program.

## Scope

- One global address per module value, exposed by the entry
- One process per test, with the report of [assertions](../driver.md)
- `arguments()` decoded from the bytes of the system

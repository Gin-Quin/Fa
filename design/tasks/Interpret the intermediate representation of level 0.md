---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-0, interpreter, tests]
ids: []
depends-on: ["[[Define the intermediate representation of level 0]]"]
---

# Interpret the intermediate representation of level 0

## Result

The reference engine executes the [IR](../intermediate-representation.md#3-meaning) and checks the promises made by the checker. Implementation in `3ae65aed3`.

[Execution tests](../../packages/interpreter/tests/execution.rs) compare stdout, stderr and exit status with the shared IR corpus. A failed write of a stop message preserves the exit status (`1e2e7911c`).

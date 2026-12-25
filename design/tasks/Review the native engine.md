---
status: backlog
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-4, native, tests]
ids: []
depends-on:
  - "[[Generate native units independently]]"
  - "[[Compile native programs from the command line]]"
---

# Review the native engine

Close level 4.

## Checks

- Every IR program and every accepted Fa program, without and with optimization
- The [legacy corpus](../../conformance/README.md#admitting-a-legacy-program) and the random programs, compared with the interpreter
- Released memory on every normal end
- [Stack](Stop%20on%20a%20call%20stack%20overflow%20on%20every%20engine.md) and [memory](Stop%20when%20memory%20runs%20out%20on%20every%20engine.md) limits
- A complete reading of the generator and of the runtime

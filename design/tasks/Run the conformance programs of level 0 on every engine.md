---
status: done
priority: P1
milestone: alpha
area: Compiler
depends-on: ["[[Lower level 0 programs to the intermediate representation]]", "[[Interpret the intermediate representation of level 0]]", "[[Generate JavaScript from the intermediate representation of level 0]]"]
tags: [compiler, tests, cli]
---

# Run the conformance programs of level 0 on every engine

Create `fa-driver` and the `fa` command. The driver chains the stages. Its tests run every program of `conformance/level-0/` on every engine and compare the result with the [expectations](../../conformance/README.md#expectations) written in the program.

## Result

`fa-driver` chains the stages as [the driver note](../driver.md) says. Its test compiles every program of `conformance/level-0/` and runs it on the interpreter and, as JavaScript of both styles, on Bun: each run does what the program announces.

The `fa` command has the commands of level 0 (`check`, `run`, `build`, `format`, `help`, `version`, and `compiler ir` and `compiler interpret` for the developers of the compiler). Its tests run the built command and compare its output, its errors, its status and the files it writes.

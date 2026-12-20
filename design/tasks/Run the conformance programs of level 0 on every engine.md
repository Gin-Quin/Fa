---
status: todo
priority: P1
milestone: alpha
area: Compiler
depends-on: ["[[Lower level 0 programs to the intermediate representation]]", "[[Interpret the intermediate representation of level 0]]", "[[Generate JavaScript from the intermediate representation of level 0]]"]
tags: [compiler, tests, cli]
---

# Run the conformance programs of level 0 on every engine

Create `fa-driver` and the `fa` command. The driver chains the stages. Its tests run every program of `conformance/level-0/` on every engine and compare the result with the [expectations](../../conformance/README.md#expectations) written in the program.

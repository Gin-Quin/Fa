---
status: todo
priority: P1
milestone: alpha
area: Compiler
depends-on: ["[[Define the intermediate representation of level 0]]"]
tags: [compiler, javascript, tests]
---

# Generate JavaScript from the intermediate representation of level 0

Create `fa-codegen-js`: a program of the [intermediate representation](../intermediate-representation.md) becomes a JavaScript module that a developer can read.

Compare the generated code with expected files, and run it on Bun.

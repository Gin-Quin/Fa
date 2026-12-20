---
status: done
priority: P1
milestone: alpha
area: Compiler
depends-on: ["[[Define the intermediate representation of level 0]]"]
tags: [compiler, javascript, tests]
---

# Generate JavaScript from the intermediate representation of level 0

Create `fa-codegen-js`: a program of the [intermediate representation](../intermediate-representation.md) becomes a JavaScript module that a developer can read.

Compare the generated code with expected files, and run it on Bun.

## Result

`fa-codegen-js` writes every valid program of level 0 as [the output note](../javascript-output.md) says, in two styles: the direct translation, and the presented one. Its examples are the programs of `packages/codegen-js/tests/programs/`, each beside the JavaScript expected for it. Every program of `conformance/ir/level-0/` runs with Bun in both styles and does what it announces.

A review found two defects, each fixed with its test: a fold after a merge moved a call before another one (`fold-after-merge`), and an integer constant outside the safe integers was written as a rounded number (now refused).

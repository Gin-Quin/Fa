---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-0, javascript, tests]
ids: []
depends-on: ["[[Define the intermediate representation of level 0]]"]
---

# Generate JavaScript from the intermediate representation of level 0

## Result

The [generator](../javascript-output.md) produces direct and presented JavaScript. Implementation in `33dc5c4c3`, reviewed in `b3e719235`.

[Expected files](../../packages/codegen-js/tests/programs/) cover both styles. Bun runs [the shared IR corpus](../../conformance/ir/level-0/). Regression cases cover reordered calls after a merge and integer constants outside the safe range.

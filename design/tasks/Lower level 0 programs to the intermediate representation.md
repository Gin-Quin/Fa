---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-0, lowering, tests]
ids: []
depends-on: ["[[Define the intermediate representation of level 0]]", "[[Check level 0 programs]]"]
---

# Lower level 0 programs to the intermediate representation

## Result

[Lowering](../lowering.md) turns checked programs into valid IR in evaluation order. Implementation in `de5bcdc92` with depth coverage in `89bd6951e`.

[Expected IR](../../packages/lowering/tests/programs/) fixes the order of operations. Accepted checker and conformance cases lower on both targets and survive validation and a text round trip.

---
status: done
priority: P1
milestone: alpha
area: Compiler
depends-on: ["[[Define the intermediate representation of level 0]]", "[[Check level 0 programs]]"]
tags: [compiler, lowering, tests]
---

# Lower level 0 programs to the intermediate representation

Create `fa-lowering`: a checked level 0 program becomes a valid program of the [intermediate representation](../intermediate-representation.md).

Compare the text form of the result with expected files. Every result passes the validator.

## Result

`fa-lowering` lowers every construct of level 0 as [the lowering note](../lowering.md) says. Its examples are the programs of `packages/lowering/tests/programs/`, each beside the IR text expected for it. A second test lowers every program the checker accepts, in its own cases and in `conformance/level-0/`, for both targets: each result passes the validator and survives the round trip through the text form.

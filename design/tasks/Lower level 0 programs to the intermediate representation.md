---
status: todo
priority: P1
milestone: alpha
area: Compiler
depends-on: ["[[Define the intermediate representation of level 0]]", "[[Check level 0 programs]]"]
tags: [compiler, lowering, tests]
---

# Lower level 0 programs to the intermediate representation

Create `fa-lowering`: a checked level 0 program becomes a valid program of the [intermediate representation](../intermediate-representation.md).

Compare the text form of the result with expected files. Every result passes the validator.

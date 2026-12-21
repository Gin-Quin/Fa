---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-0, tests, cli]
ids: []
depends-on:
  - "[[Lower level 0 programs to the intermediate representation]]"
  - "[[Interpret the intermediate representation of level 0]]"
  - "[[Generate JavaScript from the intermediate representation of level 0]]"
---

# Run the conformance programs of level 0 on every engine

## Result

The [driver](../driver.md) runs each [admitted program](../../conformance/level-0/) on the reference interpreter and both JavaScript styles under Bun (`ae359b057`). The results match the declared [expectations](../../conformance/README.md#expectations).

The CLI landed in `97971b764`. Tests exercise `check`, `run`, `build`, `format`, `help`, `version`, `compiler ir` and `compiler interpret`, including emitted files, output and exit status.

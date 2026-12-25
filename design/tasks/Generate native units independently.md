---
status: backlog
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-4, native, incremental]
ids: []
depends-on:
  - "[[Destroy values natively]]"
---

# Generate native units independently

Generate one [unit](../native-code.md#8-units) per file or import cycle without reading the bodies of the others. Link the units in several orders and compare the results.

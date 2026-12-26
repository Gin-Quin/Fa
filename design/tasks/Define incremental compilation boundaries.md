---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, incremental, architecture, modules]
ids: []
depends-on: ["[[Implement language level 2]]"]
---

# Define incremental compilation boundaries

## Result

The [design](../incremental-compilation.md) defines stable declaration keys, the facts crossing a module boundary and how a change reaches readers. [Clean builds on both layouts](../journal.md#incremental-compilation-design-before-level-3) established the expected results for edits and their reversals.

[Level 3](Implement%20language%20level%203.md) carries ownership and effects across these boundaries. [Level 4](Implement%20language%20level%204.md) separates native code generation into units. [Reusing results](Reuse%20compilation%20results%20across%20edits.md) followed level 4 with a simpler rule: only function bodies are reused.

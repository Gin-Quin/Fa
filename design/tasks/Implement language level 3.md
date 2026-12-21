---
status: backlog
priority: Non classée
milestone: alpha
area: Compiler
tags: [compiler, levels, level-3, ownership, references, effects]
ids: []
depends-on: ["[[Implement language level 2]]"]
---

# Implement language level 3

Analyze ownership in the [IR](../intermediate-representation.md#6-what-the-later-levels-add). Cover copies, moves, references, destructors and effects.

## When the level opens

Use the [reference rules](../../documentation/advanced/reference-checking.md) to check which facts survive a call. Exercise destruction on return, failure and loop exits.

Follow the [level rules](../compiler-architecture.md#rules-of-the-rebuild) and [review legacy cases](../../conformance/README.md#admitting-a-legacy-program) before admitting them.

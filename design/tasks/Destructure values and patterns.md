---
status: done
priority: P2
milestone: alpha
area: Checker
tags: [checker, level-2, destructuring, patterns]
ids: []
---

# Destructure values and patterns

## Acceptance

Exercise declarations, parameters, patterns in matches and loops. Read the source once and test aliases, missing fields, defaults and nested patterns.

## Result

`35649d6b5` · `46cc92db0` · `6891c2c32` · `5a22a5e7a` · `b8df42dc4` · `87d56813d` · `156f514a6`

[Programs](../../conformance/level-2/destructuring/) cover declarations, parameters, loops, matches, nested defaults and aliases. The checked bindings preserve evaluation order and literal facts. The [parameter example](../../packages/lowering/tests/programs/parameter_pattern.ir) shows the reads in the shared IR.

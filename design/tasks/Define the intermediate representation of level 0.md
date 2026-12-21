---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-0, ir, tests]
ids: []
---

# Define the intermediate representation of level 0

## Result

The [IR](../intermediate-representation.md) has a text format, parser, printer and validator. Implementation in `e0ad188df` and review fixes in `21826de09`.

[IR tests](../../packages/ir/tests/) round-trip valid examples, isolate broken rules and distinguish syntax errors from validation failures.

---
status: done
priority: P2
milestone: alpha
area: JavaScript
tags: [javascript, level-1, numbers, codegen, levels]
ids: ["1"]
depends-on: ["[[Run the conformance programs of level 0 on every engine]]"]
---

# Write integers narrower than Int53 in JavaScript

## Result

[Slice 1](Implement%20language%20level%201.md) added integer ranges within `Int53` in `4934b60d1`. [The generator](../javascript-output.md#34-checks-and-stops) selects either the original helper or one taking narrower bounds and the type name.

Shared [IR programs](../../conformance/ir/level-1/) run on Bun in both styles. The review in `50a75a32c` consolidated helper definitions, the safe integer bound and depth tracking in handlers.

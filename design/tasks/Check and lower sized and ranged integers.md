---
status: done
priority: P2
milestone: alpha
area: Checker
tags: [checker, level-1, numbers, lowering, levels]
ids: ["1"]
depends-on: ["[[Run the conformance programs of level 0 on every engine]]"]
---

# Check and lower sized and ranged integers

## Result

[Slice 1](Implement%20language%20level%201.md) introduced [sized and ranged integers](../checker.md#51-sized-and-ranged-integers) in `43f0eac01`. Lowering carries the range of each local and the type name of each checked operation.

[Integer programs](../../conformance/level-1/integers/) run on both engines. Review fixes covered range proofs, character columns, nested branches, dropped values, parenthesized types, depth limits and the JavaScript bound.

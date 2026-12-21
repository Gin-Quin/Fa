---
status: done
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-1, numbers, tuples]
ids: []
---

# Use constant integer bounds and tuple positions

## Acceptance

Use one rule for closed integer expressions in bounds, inline capacities and tuple positions. Test target limits, rejected dynamic indices and both reads and writes.

## Result

`1caa705a8` · `8befe3795` · `f1339b095`

[Checked constant expressions](../checker.md#51-sized-and-ranged-integers) select bounds, inline capacities and tuple positions. The checker uses the target bounds and rejects a runtime expression where the type depends on the result.

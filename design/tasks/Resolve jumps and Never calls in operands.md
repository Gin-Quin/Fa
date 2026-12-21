---
status: backlog
priority: P3
milestone: alpha
area: Checker
tags: [checker, level-1, control-flow, lowering]
ids: ["5b"]
---

# Resolve jumps and Never calls in operands

Finish the remaining operand question from [slice 5b](../checker.md#513-never). Function results of type `Never` already work. Operand position still gets `E-LEVEL-1`.

## Acceptance

- Determine the admitted forms for `1 + return`, `return fail()` and `value ?? return`. Record any explicit deferral against its intended level.
- Test that earlier operands run once and later operands cannot run after a jump. Check joins and unreachable code diagnostics.

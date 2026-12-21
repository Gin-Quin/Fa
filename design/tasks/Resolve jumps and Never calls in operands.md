---
status: done
priority: P3
milestone: alpha
area: Checker
tags: [checker, level-1, control-flow, lowering]
ids: ["5b"]
---

# Resolve jumps and Never calls in operands

Finish the remaining operand question from [slice 5b](../checker.md#513-never). Apply the rule for a result of type `Never` to an operand as well.

## Acceptance

- Determine the admitted forms for `1 + return`, `return fail()` and `value ?? return`. Record any explicit deferral against its intended level.
- Test that earlier operands run once and later operands cannot run after a jump. Check joins and unreachable code diagnostics.

## Result

`bca4617a7` · `0a3dcaa72`

An [operand that leaves](../../conformance/level-1/never/operands.fa) ends evaluation. The prefix runs once, a later operand is unreachable and a [call returning `Never`](../checker.md#513-never) supplies no value to a join.

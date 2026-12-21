---
status: done
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-1, integration, numbers, checker, ir, javascript]
ids: ["6c3"]
---

# Integrate numeric constants and float methods

Review `122482603` and `7532093e3` on `worktree-agent-a94ab7651ac14fcfe`. Check the [numeric constants](../../documentation/values/numbers.md#constants) and the shared lookup for built-in members. The branch assigns calls on built-in types to their type’s level and leaves user-defined methods at level 2.

## Acceptance

- Preserve `items.length`, integer limits and the four float constants. Cover `floor`, `ceil`, `truncate`, `round`, `sqrt`, `abs`, `isNaN` and `isFinite` for both float widths.
- Check halfway rounding, negative zero and NaN on both engines. Reconcile array inference in lowering and keep the existing checker section 5.25 for errors.
- Run `just test` after integration, including the new source and IR cases.

## Result

`37142b37c`

Integrated both commits with the shared [member lookup](../checker.md#526-built-in-members). Both float widths and array length pass on all active engines.

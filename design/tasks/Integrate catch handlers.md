---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-1, integration, errors, checker, lowering]
ids: ["15b2"]
---

# Integrate catch handlers

Review `4b528c522` on `slice-15b2` against the [handling rules](../../documentation/values/errors.md#handling-errors-with-catch). The IR already handles failures. This change brings handlers to Fa source.

## Acceptance

- Check `catch` and `do … catch`, including partial rethrow. A handler joins facts at failure sites and cannot assume a successful return.
- Reconcile `packages/lowering/src/lib.rs` with the array changes. Exercise a handler that returns `[]` for an expected array type and a `do` block that reads the old destination.
- Run the branch’s `the-documented-score-handlers.fa` on both engines and `just test` after integration.

## Result

`fe3d40e3c`

The [shared destination case](../../conformance/level-1/errors/a-handler-can-supply-an-empty-array.fa) verifies both array inference and evaluation order through a handler. The full suite passed on the integrated tree.

---
status: done
priority: P1
milestone: alpha
area: Checker
tags: [checker, level-3, effects, references]
ids: []
depends-on:
  - "[[Resolve places and borrowed references]]"
---

# Check mutation and invalidation effects

## Acceptance

- Check [declared effects](../../documentation/advanced/reference-checking.md#what-a-body-may-do) on parameters, receivers and [module values](../../documentation/values/declaring-values.md#changes-from-functions). Follow direct calls, defaults, recursion and callbacks.
- Supply [resolved effects](../incremental-compilation.md#what-crosses-a-module-boundary) to callers across files. Check mutation on both success and failure and retain guarantees only on the exits where they hold.
- Reject reads of an invalidated reference, including invalidation by a later operand of the same expression. Test disjoint paths and [references held across a call](../decisions.md#a-held-reference-protects-every-place-on-the-path).
- Follow the [declared effects of callbacks](../decisions.md#exact-declared-effects). A borrowed callback can pass additional errors through the receiver to its caller. Exercise [forwarding and interception](../../documentation/functions/defining-functions.md#functions-as-parameters) and require stored callbacks to declare their errors.

## Result

Each signature carries the [changes a call can make](../checker.md#effects). A private expression body infers them. Any other body must declare them.

| Acceptance | Programs |
| --- | --- |
| Declared effects | [Parameters](../../conformance/level-3/effects/parameter.fa) · [receivers](../../conformance/level-3/effects/methods.fa) · [module values](../../conformance/level-3/effects/module.fa) · [defaults](../../conformance/level-3/effects/default.fa) · [recursion](../../conformance/level-3/effects/recursive.fa) |
| Success and failure | [Changes kept after a failure](../../conformance/level-3/effects/throw.fa) · [guarantees after a join](../../conformance/level-3/contracts/joins.fa) |
| Invalidated references | [Later operand](../../packages/checker/tests/cases/effects/held.fa) · [independent paths](../../conformance/level-3/effects/independent.fa) · [indices from the end](../../conformance/level-3/effects/from-end.fa) |
| Callbacks | [Borrowed](../../conformance/level-3/effects/borrowed-callback.fa) · [forwarded](../../conformance/level-3/effects/forward.fa) · [stored](../../packages/checker/tests/cases/effects/stored.fa) |
| Across files | [Changed interface](../../packages/driver/tests/ownership.rs) |

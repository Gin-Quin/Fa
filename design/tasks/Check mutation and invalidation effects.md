---
status: blocked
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

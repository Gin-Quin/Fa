---
status: todo
priority: P1
milestone: alpha
area: Analyzer
tags: [analyzer, calls, methods, generics, javascript, native]
---

# Keep the receiver on grouped and specialized method calls

[Call a method in parentheses](../reviews/repros/alpha-bindings/grouped-method.fa) or [specialize the method explicitly](../reviews/repros/alpha-bindings/explicit-method/application/main.fa) on [an imported type](../reviews/repros/alpha-bindings/explicit-method/library/options.fa). Both checks at `8cf0cddbc` accept these fully supplied calls. JavaScript and native builds fail. Removing the parentheses or letting the compiler infer the same type produces `3 5 8` everywhere.

Preserve a single evaluated receiver and the [direct method call](../../documentation/functions/defining-functions.md#methods-and-function-pointers) through grouping and specialization. Check renamed and qualified imports and a local declaration. The local explicit call also gives `GN007`. With only the first and last arguments written, require `3 42 8`. When only the seed is supplied, require `3 42 9`. Preserve the distinction from a [method used as a value](Reject%20instance%20method%20values%20before%20code%20generation.md) and from [a call with explicit self](Call%20methods%20through%20an%20imported%20type.md).

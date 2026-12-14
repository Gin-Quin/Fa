---
status: todo
priority: P1
milestone: alpha
area: Reactivity
tags: [javascript, reactivity, ownership]
---

# Dispose local JavaScript watches in every expression

The [scope lifetime](../../documentation/advanced/reactivity.md#lifetime) applies to every executed watch, including those held in same-scope collections. On Bun a function’s local array still prints `element 5` after return. A function, block, loop or test must dispose its local watches on every exit before the enclosing flush.

Reproduce with `design/reviews/repros/native-element-subscription-stop/function-array.fa`, `review-1/inner-scopes.fa` and `review-1/test-body-held` below the same folder. Also check the [conditional, default and repeated expressions](Register%20conditional%20and%20repeated%20native%20watches.md). Run each cleanup once, in reverse order, even after partial evaluation. Preserve module watches, explicit stop and ordinary destruction order. See [subscription confinement](Close%20escaped%20subscriptions%20at%20scope%20exit.md).

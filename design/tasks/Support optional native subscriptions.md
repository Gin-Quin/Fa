---
status: backlog
priority: Non classée
area: Reactivity
tags:
  - native
  - types
  - reactivity
---

# Support optional native subscriptions

See `design/reviews/repros/native-element-subscription-stop/review-1/`.

`let optional: Subscription? = watch { … }` is refused natively as unsupported, Bun runs it.

[References held across operations](../todo.md#References%20held%20across%20operations)

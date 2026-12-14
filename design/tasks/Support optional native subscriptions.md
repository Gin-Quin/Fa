---
status: backlog
priority: Non classée
milestone: beta
area: Reactivity
tags:
  - native
  - types
  - reactivity
---

# Support optional native subscriptions

See `design/reviews/repros/native-element-subscription-stop/review-1/`.

`let optional: Subscription? = watch { … }` is refused natively as unsupported, Bun runs it.

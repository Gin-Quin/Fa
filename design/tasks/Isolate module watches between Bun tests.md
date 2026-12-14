---
status: backlog
priority: Non classée
area: Reactivity
tags:
  - javascript
  - tests
  - reactivity
---

# Isolate module watches between Bun tests

See `design/reviews/repros/native-element-subscription-stop/review-1/`.

On Bun, `fa test` lets a module's `watch` blocks made for one test run in the next (`test-module-held`, an extra `other 1`, native forks per test).

[References held across operations](../todo.md#References%20held%20across%20operations)

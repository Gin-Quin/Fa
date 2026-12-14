---
status: backlog
priority: Non classée
area: Reactivity
tags:
  - native
  - reactivity
---

# Allow module watches in split native builds

See `design/reviews/repros/native-element-subscription-stop/review-1/`.

The split build refuses a module value holding a `watch` and compiles as one module (`lower/units.rs:1505`, the `Dispose` entry left by `fa.init.*`).

[References held across operations](../todo.md#References%20held%20across%20operations)

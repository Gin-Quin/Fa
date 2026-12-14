---
status: backlog
priority: Non classée
milestone: alpha
area: Reactivity
tags:
  - native
  - reactivity
---

# Initialize native held watches only once

See `design/reviews/repros/native-element-subscription-stop/review-1/`.

The original report described two initializations of the library module’s held blocks on native.

On `1a904fba1` the [original package](../reviews/repros/native-element-subscription-stop/review-1/package-module/) and [the control](../reviews/repros/native-element-subscription-stop/review-1/test-module-held/) each print `element 0` and `other 0` exactly once before `start` with `fa run --target=native`, with `FA_JIT=0` and in linked builds at both optimization levels. The native test runner also initializes the held watches once per test. The [existing initialization test](../../packages/cli/tests/testing.rs) checks test-file values. Cover the same package with and without test-file values in the [entry flush regression](Flush%20native%20module%20watches%20when%20the%20entry%20returns.md).

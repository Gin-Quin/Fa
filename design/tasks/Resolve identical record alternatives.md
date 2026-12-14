---
status: backlog
priority: Non classée
area: Runtime
tags:
  - types
  - runtime
---

# Resolve identical record alternatives

**Written alternatives with identical fields are one type.** `Person | Greeting` (same fields, different methods): `member is Greeting` warns "always true" and every engine prints `true true`, against "Written alternatives with identical fields" of the unions page. Program: `design/reviews/repros/js-union-is/review-1/written-alternatives.fa`.

[Runtime type tests and printing](../todo.md#Runtime%20type%20tests%20and%20printing)

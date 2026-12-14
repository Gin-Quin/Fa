---
status: backlog
priority: Non classée
area: Runtime
tags:
  - interpreter
  - codegen
  - types
  - runtime
---

# Narrow wider union values at compile time

**At compile time, a value with more fields than its member type passes the test of both members.**
`{ x, radius, label }` passed as a `Circle`, then stored in `Point | Circle`: Bun and native copy it into the member type (`run false true`); the interpreter keeps the wide object (`static true true`). The conversion to an object member should keep its fields only. Program: `design/reviews/repros/js-union-is/review-1/wide-object.fa`.

[Runtime type tests and printing](../todo.md#Runtime%20type%20tests%20and%20printing)

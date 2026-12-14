---
status: backlog
priority: Non classée
area: Ownership
tags:
  - javascript
  - tests
  - patterns
  - ownership
---

# Destroy destructured module values in Bun tests

**On Bun, a destructured module-level value of a test file is not fresh for the next test.**
`mutable (left, right) = (announce("left"), announce("right"))` in a test file, the first test changes `left`: Bun doesn't initialize it again before the second test, which fails, against D33; native and wasm initialize it before each test. Program: `design/reviews/repros/native-crash-leftovers/review-1/test-file-values/` (`fatest.sh`).

[Moves, destruction and temporary values](../todo.md#Moves,%20destruction%20and%20temporary%20values)

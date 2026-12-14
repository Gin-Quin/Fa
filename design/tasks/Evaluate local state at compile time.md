---
status: backlog
priority: Non classée
milestone: beta
area: Reactivity
tags:
  - interpreter
  - codegen
  - calls
  - reactivity
---

# Evaluate local state at compile time

**Compile-time evaluation stops at a `state` local (`AN001`, pre-existing; found by call-matrix, 2026-12-10).**
`function exercise = (): String => { state input = [1, 2, 3] … }` then `static result = @exercise()`: "`state` declarations can't be evaluated at compile time yet"; a `state` local read in the same call is a plain local at compile time (no watcher can run). See the `static` failure in the [call matrix](../../packages/cli/tests/call-matrix/expected-failures.txt).

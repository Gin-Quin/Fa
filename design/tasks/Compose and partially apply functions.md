---
status: done
priority: P2
milestone: alpha
area: Checker
tags: [checker, level-2, functions, arguments]
ids: []
depends-on: ["[[Store and call functions and closures]]"]
---

# Compose and partially apply functions

## Acceptance

Check the callable values created by `with` and `then`, including argument order, error propagation and contract compatibility. Exercise variadic parameters, spread arguments and the resulting call signatures.

## Result

`222adaaa5` · `9e049e188` · `0a8672b24` · `4a331b07a`

[Executable examples](../../conformance/level-2) and [diagnostic cases](../../packages/checker/tests/cases/function_values) exercise argument order, defaults, partial application, composition, contracts, propagation and variadic calls.

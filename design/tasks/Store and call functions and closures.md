---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-2, functions, ir, javascript, interpreter]
ids: []
---

# Store and call functions and closures

## Acceptance

Support function types, function values, closures and indirect calls through the shared IR. Check capture lifetimes within the level, result types, error paths and compatibility of preconditions and guarantees.

## Result

`2045be5a4` · `21f7ce8c1` · `dd6c6fac2` · `1d7ae8f0e` · `b563a66da` · `d9db26b02` · `295bab46f` · `44d5e823d`

The checker retains the callable signature and its contract. Direct references and lexical captures become closures with typed calls. [Local functions](../../conformance/level-2/local-functions.fa) exercise invocation, storage, recursion and captures. An [inferred cycle](../../conformance/modules/level-2/inferred-callback-cycle) through a callback requires a written result. [Console calls](../../conformance/level-2/console-spreads.fa) accept collection spreads and adapt to a variadic function type with a fixed prefix.

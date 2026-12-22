---
status: done
priority: P2
milestone: alpha
area: Compiler
tags: [compiler, level-2, generics, functions, types]
ids: []
---

# Check generic declarations and applications

## Acceptance

Exercise generic types and functions, explicit and inferred arguments, bounds and invalid applications. Retain the identity of each instantiation through checking and both engines.

## Result

`ba3c74110` · `bbd867718` · `4b301f677` · `ecdf4bf4f` · `20d569582` · `d1082681d` · `1f183c0de` · `1ea73b2b3` · `4b3f880f2` · `a6d563b14`

The [checker](../../packages/checker/src/generics.rs) registers generic declarations in their own scope and specializes them by argument list. [Examples](../../conformance/level-2/generics) exercise inference, defaults, exact value arguments, constrained methods, type functions, recursive calls and callbacks. Named compositions and partial applications keep the remaining parameters. The [cross-file cases](../../conformance/modules/level-2/generic-exports) cover exported templates. [Specialized errors](../../conformance/level-2/generics/error-values.fa) join `Error` regardless of declaration order. [Checker cases](../../packages/checker/tests/cases/generics) reject invalid bodies and applications.

The interpreter and both JavaScript outputs receive concrete functions and types. [Ownership](Implement%20language%20level%203.md) and general compile-time evaluation remain separate levels.

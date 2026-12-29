---
status: todo
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-7, metaprogramming]
ids: []
depends-on: ["[[Implement language level 6]]"]
---

# Evaluate code at compile time

[Metaprogramming](../../documentation/advanced/metaprogramming.md): `static` values, calls with `@`, `@for` and the [description of a type](../../documentation/types/types-at-runtime.md).

- The interpreter already runs the checked program. Settle how a value that it computes comes back into the program, and how a type that depends on one is checked.
- Record the inputs available to the evaluation. A file read at compile time is an input of the build: follow [static inputs](../incremental-compilation.md#processing-a-revision), and test a change to this file with all Fa sources unchanged.
- An evaluation needs a limit, and its error names the code that ran.

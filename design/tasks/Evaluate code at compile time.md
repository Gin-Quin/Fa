---
status: done
priority: P1
milestone: alpha
area: Compiler
tags: [compiler, level-7, metaprogramming]
ids: []
depends-on: ["[[Implement language level 6]]"]
---

# Evaluate code at compile time

[Metaprogramming](../../documentation/advanced/metaprogramming.md): `static` values, calls with `@`, `@for` and the [description of a type](../../documentation/types/types-at-runtime.md).

[The design](../compile-time.md) explains how the check asks for a value and how the interpreter answers. The [programs](../../conformance/level-7/compile-time/) run on every engine. [Command tests](../../packages/cli/tests/command/compile_time.rs) cover the configuration and files, and [session tests](../../packages/driver/tests/session.rs) a change of a constant or of a file that the compiler read.

What remains elsewhere:

- `@parseJson` comes with [JSON](Read%20and%20write%20JSON.md), and `@import` with remote packages.
- A `when` on a constant that is only a value, like a schema, can't choose a type. Use `if … is …`, or change the schema with a function.
- `@if` and `@for` can't hold the declarations of a component.

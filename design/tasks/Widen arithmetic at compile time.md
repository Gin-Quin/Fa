---
status: backlog
priority: Non classée
area: Arithmetic
tags:
  - codegen
  - interpreter
  - arithmetic
---

# Widen arithmetic at compile time

**Compile-time widened arithmetic.**
`comptime::lower::arithmetic` takes its check range from the expression's storage type instead of the compute width / widened sink. An Int8 parameter's `value %% 65537` returned to Int128 prints 65409 on Bun/native for -128, but `@` reports META013. The archived pre-review compiler does the same. Reproduction: `design/reviews/repros/perf-arrays/signed-wide-comptime.fa`; preserve intermediate compute checks and final sink checks when fixing it.

[Test harness and performance](../todo.md#Test%20harness%20and%20performance)

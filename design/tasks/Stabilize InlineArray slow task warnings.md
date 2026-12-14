---
status: backlog
priority: Non classée
area: Tests
tags:
  - tests
  - diagnostics
  - concurrency
  - collections
---

# Stabilize InlineArray slow task warnings

**InlineArray wasm/O0 slow-task warning instability.**
The full 76-program matrix matched exact values/destruction counts and successful allocator exits, then four cases failed its empty-stderr assertion on the existing slow-task warning: `float32`, `float64`, `int32`, `uint64` (52–97 ms at the end of main, 2026-11-17 shared-host validation). The generator, harness and slow-task clock are unchanged from main. Reproduce with LLVM enabled: `FA_INLINE_MATRIX_FILTER=float32 cargo test -p fa-codegen-llvm --test main inline_array_matrix::` (also the other three names). Investigate host-load sensitivity while preserving exact output, lifetime/leak checks and real scheduler diagnostics.

[Test harness and performance](../todo.md#Test%20harness%20and%20performance)

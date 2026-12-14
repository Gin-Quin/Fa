---
status: backlog
priority: Non classée
area: Tests
tags:
  - tests
  - coverage
---

# Stabilize the test harness environment

`cargo test -p fa-codebase-parser` still resolves `libc []` and `once_cell [alloc, race, std]` against the workspace's (its own test build only). Constant waits left in the harnesses: `packages/language-server/tests/disk.rs` (20 s, 5 s, 10 s), `stdio.rs` (10 s), `dependencies.rs` (`WAIT`, 30 s: its background clone of a `git+file` dependency missed it at a load of 29 in the validation of `integrate/bn`, 2026-12-11, and took 0.3 s alone), `packages/codegen-llvm/tests/inline_array_matrix.rs` (180 s): `time_limit` (`packages/analyzer/tests/support/time_limit.rs`) when one fails under load.

[Returned tasks and cancellation](../todo.md#Returned%20tasks%20and%20cancellation)

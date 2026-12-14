---
status: backlog
priority: Non classée
milestone: release
area: Compilation
tags:
  - ownership
  - codegen
  - compilation
---

# Evaluate full LTO in release builds

**Release builds.** Evaluate full LTO with the runtime merged into the program. It gave the fastest execution tested (3.68 ms versus 6.19 ms with the runtime separate), but linking alone took 52.91 s versus 24.29 s. Test parallel code generation with the merged runtime and track peak memory and binary size.

[Native compilation audit and reproduction command](../../benchmarks/HISTORY.md#native-compilation-audit-of-2026-12-13)

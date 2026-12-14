---
status: backlog
priority: Non classée
milestone: release
area: Compilation
tags:
  - native
  - codegen
  - ownership
  - compilation
---

# Measure the effect of LLVM IR volume on build time

**LLVM IR volume.** Test whether excessive IR is the main cause of slow native compilation. LTO accounted for 82.5% of the build. Replacing string keys and labels with integers cut compilation from 29.45 s to 16.85 s. Simplify the IR for string interpolation, copies and cleanup. Measure instruction counts and compilation time with the original string workload.

[Native compilation audit and reproduction command](../../benchmarks/HISTORY.md#native-compilation-audit-of-2026-12-13)

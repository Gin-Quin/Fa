---
status: backlog
priority: Non classée
area: Performance
tags:
  - tooling
  - unions
  - native
  - performance
---

# Reduce redundant union box helpers in small packages

**LLVM IR in small packages.** The [20-file comparison](../../benchmarks/results/2026-12-13-llvm-ir.md#other-sizes-and-seeds) still exceeds Rust. Measure which per-module union box helpers can be omitted when other units and the entry never use them. Check separate compilation, error formatting and the object cache before changing their emission.

[4. Performance](../todo.md#4.%20Performance)

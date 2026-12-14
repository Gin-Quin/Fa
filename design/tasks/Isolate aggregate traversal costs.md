---
status: backlog
priority: Non classée
milestone: next
area: Benchmarks
tags:
  - performance
  - benchmarks
depends-on:
  - "[[Port recursive benchmarks to growing pool links]]"
---

# Isolate aggregate traversal costs

**Aggregates.** Separate traversal differences in `scene` from cache and layout costs in `sexp`, `interp` and `records`. Compare like structures after the pool ports.

[Benchmark protocol and baseline](../../benchmarks/README.md#native-performance-audit)

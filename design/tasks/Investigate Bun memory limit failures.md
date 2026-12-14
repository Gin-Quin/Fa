---
status: backlog
priority: Non classée
milestone: release
area: Benchmarks
tags:
  - javascript
  - performance
  - benchmarks
---

# Investigate Bun memory limit failures

**Bun.** Recheck the 512 MiB failures in `push`, `records`, `sexp`, `strlist` and `sum`. Make both byte builders portable without disabling `E-NUM-19`.

[Benchmark protocol and baseline](../../benchmarks/README.md#native-performance-audit)

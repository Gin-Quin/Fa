---
status: backlog
priority: Non classée
milestone: beta
area: Compilation
tags:
  - codegen
  - native
  - compilation
ids:
- WP4
---

# Default development builds to O0

**Development builds.** Make `-O0` the default outside release mode for fast iteration. The native build took 2.02 s at `-O0` versus 19.90 s at `-O1`. Recheck cold builds and cached runs after edits. With `fa run --target=native -O0`, editing the entry point rebuilt one of 102 units and printed the updated result in 0.44 s.

WP4 — Confirm whether native run should keep O3. ORC, fork isolation and O0 tests are integrated.

[Native compilation audit and reproduction command](../../benchmarks/HISTORY.md#native-compilation-audit-of-2026-12-13)

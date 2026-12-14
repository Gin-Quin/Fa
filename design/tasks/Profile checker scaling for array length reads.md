---
status: backlog
priority: Non classée
milestone: release
area: Benchmarks
tags:
  - performance
  - collections
  - checks
  - benchmarks
---

# Profile checker scaling for array length reads

**`fa check` of one file grows faster than its functions when they read an array parameter's length (cleanup audit 2026-12-10d; pre-existing, debug binaries, not attributed).**
A file of N functions `(value: Array<Integer>): Integer => { let size = value.length; size }`: 0.94 s for 2,000, 2.03 s for 4,000, 7.55 s for 8,000 (half a millisecond a function, then one), where N functions `value + i` take 0.17 s, 0.38 s and 0.66 s, and N functions `value.push(i)` under `mutates value` 0.41 s, 0.85 s and 1.67 s; the same times on the binaries of `ec994d66`. First to find which pass it is (the agents can't run `perf` on the machine: `perf_event_paranoid` is 4). Generator: `design/reviews/repros/cleanup-2026-12-10d/many-functions.py <count> length|push|add`.

[Benchmark protocol and baseline](../../benchmarks/README.md#native-performance-audit)

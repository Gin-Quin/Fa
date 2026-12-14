---
status: backlog
priority: Non classée
area: Tests
tags:
  - tests
  - checks
  - reactivity
  - concurrency
ids:
- G7
---

# Check fixtures omitted by the stall harness

**The fixtures `scripts/stall-fixtures.sh` doesn't run (G7; stall-fixtures, stall-fixtures-rest and stall-fixtures-last, 2026-12-10).**
The single-file fixtures that call `sleep` pass it at 1 % on Bun and natively (`FA_STALL_TARGET=native`); it skips the 8 multi-file fixtures (`flush-point-facts-files.fa`, `lend-module-value.fa`, `review2-async-reference-imports.fa`, `optional-call-imports.fa`, `written-method-origins-async-awaited.fa`, `async-worker-pool.fa`, `async-worker-stress.fa`, `units-async.fa`) and the 7 that don't build alone for a target (on both: the five reactivity cases `flush-point-facts.fa`, `iteration-flush-watch.fa`, `iteration-flush-watch-derived.fa`, `observer-facts-flush.fa`, `reference-flush-watch.fa`, and `std-io.fa`; on Bun `blocking-targets.fa`, natively `optional-calls.fa`). Check them by hand with the patterns of `design/agents/engineer.md` (events, not margins), or teach the script a package.

[Narrowing, field order and test coverage](../todo.md#Narrowing,%20field%20order%20and%20test%20coverage)

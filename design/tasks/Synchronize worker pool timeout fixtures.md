---
status: backlog
priority: Non classée
area: JavaScript
tags:
  - javascript
  - tests
  - concurrency
---

# Synchronize worker pool timeout fixtures

**Worker-pool timeout fixture readiness.**
The one-millisecond success case after restart in `packages/codegen-llvm/tests/programs/async-worker-pool.fa` can time out on Node under the concurrent JS harness: its 1,000 ms budget includes replacement startup/import. Add explicit readiness synchronization around the timed-work assertion instead of relying on a larger cold-start allowance. Preserve timeout/restart/state checks and common target outputs; the isolated and serial-corpus controls distinguish host contention. Reproduce under shared-host load with `taskset -c 0-4 env CARGO_BUILD_JOBS=2 cargo test -p fa --test programs -- --nocapture` (default test parallelism); the failing Node output has `-1` instead of `3` after the intentional timeout. Control: `FA_PROGRAMS=async-worker-pool` with `--test-threads=1` runs the unchanged fixture on Bun/Node/web in isolation.

[Exact Node/web ratchets and JavaScript follow-ups](../todo.md#Exact%20Node/web%20ratchets%20and%20JavaScript%20follow-ups)

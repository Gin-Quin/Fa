---
status: blocked
priority: P1
milestone: alpha
area: Ownership
depends-on:
  - "[[Recheck declarations and bindings in specialized key loops]]"
  - "[[Combine edits and target changes during incremental analysis]]"
  - "[[Preserve target diagnostics through quiet analysis]]"
tags:
  - concurrency
  - native
  - checks
  - tests
  - ownership
---

# Reject workers and pools on freestanding targets

A worker pool can reach a runtime without worker threads and crash (signal 11). The same target check applies to individual workers. Enforce `CONC010` at analysis for both, preserving the [worker target decision](../archive/decisions-2026-12-13.md). No lowering changes are needed.

On `1a904fba1` extract the multi-file programs and use `fa build --target=native-freestanding`. Both [the copyable-state pool](../../packages/analyzer/tests/cases/modules/worker-pool-state-copyable.fa) and [the async pool](../../packages/codegen-llvm/tests/programs/async-worker-pool.fa) build. So do [individual workers](../../packages/codegen-llvm/tests/programs/async-worker-shared.fa) and [optional calls](../../packages/analyzer/tests/cases/review/optional-worker-calls.fa). All four get `CONC010` for wasm. Keep hosted native and the supported JavaScript targets working.

The LLVM harness already passes the freestanding variant. [The session](../../packages/analyzer/src/session.rs) preserves the distinction separately from `std.build.target`, which must still evaluate to `native`. Check the execution target’s worker capability for every supported analysis path, including after a target change.

[Implementation order and acceptance criteria](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices) · [Ownership snapshots](../archive/README.md#ownership-snapshots)

Recheck the prerequisite cases with worker and pool creation on wasm and native-freestanding. Switching targets must discard stale results, including cached compile-time evaluations and interfaces, without scanning every cache once for each source file. Repeating the current target must preserve valid work.

At `100928d0d`, extract the files of [submission order](../../packages/codegen-llvm/tests/programs/async-worker-submit-order.fa) and [available room](../../packages/codegen-llvm/tests/programs/async-worker-submit-room.fa). In each directory, `fa build main.fa --target=native-freestanding -O0` succeeds. The first executable terminates with signal 11 before printing anything. The second stops with status 101 waiting on an empty channel. Both require the same `CONC010` as on wasm. Preserve their hosted execution tests.

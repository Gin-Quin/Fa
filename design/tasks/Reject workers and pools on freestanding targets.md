---
status: blocked
priority: P1
milestone: alpha
area: Ownership
tags:
  - concurrency
  - native
  - checks
  - tests
  - ownership
---

# Reject workers and pools on freestanding targets

A worker pool can reach a runtime without worker threads and crash (signal 11). The same target check applies to individual workers. Enforce `CONC010` at analysis for both, preserving the [worker target decision](../archive/decisions-2026-12-13.md). This precedes O16a. No lowering changes are needed.

On `1a904fba1` extract the multi-file programs and use `fa build --target=native-freestanding`. Both [the copyable-state pool](../../packages/analyzer/tests/cases/modules/worker-pool-state-copyable.fa) and [the async pool](../../packages/codegen-llvm/tests/programs/async-worker-pool.fa) build. So do [individual workers](../../packages/codegen-llvm/tests/programs/async-worker-shared.fa) and [optional calls](../../packages/analyzer/tests/cases/review/optional-worker-calls.fa). All four get `CONC010` for wasm. Keep hosted native and the supported JavaScript targets working.

The LLVM harness already passes the freestanding variant. [The session](../../packages/analyzer/src/session.rs) preserves the distinction separately from `std.build.target`, which must still evaluate to `native`. Check the execution target’s worker capability for every supported analysis path, including after a target change.

[Implementation order and acceptance criteria](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices) · [Ownership snapshots](../archive/README.md#ownership-snapshots)

With both an edited entry and a change of target, the incremental pipeline can reuse a factory from the previous target. Fresh analysis rejects it with two `CONC010` errors. In the reverse direction the pipeline retains the old errors. Compare both directions for freestanding and wasm against native.

In a [generic key loop](../reviews/repros/alpha-workers/keys/main.fa), instantiating the function with a nonempty key set still builds workers and a pool on both unsupported targets. The [imported factory](../reviews/repros/alpha-workers/keys-import/library/work.fa) shows the same failure. A suppressed diagnostic in an earlier pass must not prevent the concrete instance from reporting the error.

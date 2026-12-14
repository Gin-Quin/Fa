---
status: backlog
priority: Non classée
milestone: alpha
area: Ownership
tags:
  - concurrency
  - checks
  - tests
  - ownership
---

# Reject freestanding WorkerPool programs

**Freestanding WorkerPool rejection is lost.** The LLVM harness uses the native analysis target for freestanding, so a pool can reach a runtime without worker threads and crash (signal 11). The new copyable-state fixture reproduces it; like the existing `async-worker-pool.fa`, its runnable coverage excludes freestanding. Preserve the target distinction and report CONC010, as required by the worker target decision. This precedes O16a (no lowering changes in that fix).

[Implementation order and acceptance criteria](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices) · [Ownership snapshots](../archive/README.md#ownership-snapshots)

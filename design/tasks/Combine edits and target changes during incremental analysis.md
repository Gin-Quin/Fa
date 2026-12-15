---
status: blocked
priority: P1
milestone: alpha
area: Analyzer
tags: [analyzer, checks, concurrency, tests]
---

# Combine edits and target changes during incremental analysis

With both an edited entry and a change of target, the incremental pipeline can reuse a factory from the previous target. Fresh analysis rejects it with two `CONC010` errors. In the reverse direction the pipeline retains the old errors. Compare both directions for freestanding and wasm against native.

On `1a904fba1`, analyze a native package with an imported factory for a worker and a pool. Edit only the entry by appending a comment, change to wasm, and give [the pipeline](../../packages/analyzer/src/pipeline.rs) both the edited module and a retarget request. The factory reads the target but is skipped. Clean analysis reports the two errors. The same issue occurs in reverse.

Reuse a unit only if its source, target inputs and dependency interfaces are all current, including when a caller changes the target without a separate flag. Retain reuse for independent units and scans. Compare diagnostics, locations and interfaces with clean analysis for edits, retargeting and both together, including native versus native-freestanding for target-sensitive primitives.

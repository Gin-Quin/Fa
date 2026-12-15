---
status: blocked
priority: P1
milestone: alpha
area: Analyzer
depends-on: ["[[Refresh compile-time calls when their inputs change]]", "[[Track target widths when resolving C integer types]]", "[[Track target bounds in compile-time arithmetic]]"]
tags: [analyzer, checks, concurrency, tests]
---

# Combine edits and target changes during incremental analysis

With both an edited entry and a change of target, the incremental pipeline can reuse a factory from the previous target. Fresh analysis rejects it with two `CONC010` errors. In the reverse direction the pipeline retains the old errors. Compare both directions for freestanding and wasm against native.

On `1a904fba1`, analyze a native package with an imported factory for a worker and a pool. Edit only the entry by appending a comment, change to wasm, and give [the pipeline](../../packages/analyzer/src/pipeline.rs) both the edited module and a retarget request. The factory reads the target but is skipped. Clean analysis reports the two errors. The same issue occurs in reverse.

Reuse a unit only if its source, target inputs and dependency interfaces are all current, including when a caller changes the target without a separate flag. Retain reuse for independent units and scans. Compare diagnostics, locations and interfaces with clean analysis for edits, retargeting and both together, including native versus native-freestanding for target-sensitive primitives.

[Indirect compile-time guards](Refresh%20compile-time%20calls%20when%20their%20inputs%20change.md) must be current when a module reads the execution target directly as well. Rechecking just the worker creation against a stale guard can reject a valid target switch or lose a required refusal. Compare the edited and unedited cases, including empty dirty sets, shared type stores and retained reports.

Use a local guard too. Both the [width of a C integer](Track%20target%20widths%20when%20resolving%20C%20integer%20types.md) and [a caught integer conversion](Track%20target%20bounds%20in%20compile-time%20arithmetic.md) can change the branch without calling an imported function. Repeat both directions with the entry edited and compare the selected branch, any diagnostic and its span with a fresh check.

---
status: backlog
priority: Non classée
milestone: next
area: Performance
tags:
  - checks
  - ownership
  - performance
  - references
ids:
- O35
depends-on:
  - "[[Support async with and static generic specialization]]"
  - "[[Support compile-time instances and factory constants]]"
  - "[[Transfer worker and pool arguments and results]]"
  - "[[Complete deferred key loop effects and copies]]"
  - "[[Dispatch and destroy origin unions in both backends]]"
  - "[[Complete static type field enumeration]]"
---

# Measure analyzer pass reduction

**O35 — Measured pass reduction.**
Reimplement only F→P optimization differences: shared scan parents, read/reference reuse, lazy region facts; preserve latest semantic code/closed facts. ([§3.4, slice 35](../reviews/ownership-wip-2026-11-15.md#34-ordered-focused-slices)) Must satisfy: all preceding ownership sections; deterministic diagnostics and unchanged semantic behavior. Measure after the semantic work stabilizes. Wait for the owner before starting.

- Share the parent tables from the analyzer scan.
- Compute region facts lazily.
- Derive reference roots from evaluated facts.
- Reuse read indexes for escape analysis.

**Checker provenance worklist reuse, O35 (1–3 days per slice; hypothesis 2–5% CPU).**
Reuse evaluated producer/read/reference lists and avoid storing proven-empty origin state. Primitive borrowed values still carry owner contracts; type-only pruning is unsound. `record_value_origins` has 1.61% exclusive /8.80% inclusive cost. Require stable ownership semantics, the full reference matrix and P10 diagnostics.

[Ownership snapshots](../archive/README.md#ownership-snapshots)

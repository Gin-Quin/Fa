---
status: backlog
priority: Non classée
milestone: next
area: Benchmarks
tags:
  - strings
  - ownership
  - performance
  - benchmarks
---

# Optimize contiguous Bytes copy and fill loops

**Bytes copy/fill loops.**
Optional optimization: recognize proven contiguous indexed loops as `set(subarray)` / `fill` on JavaScript (and block operations natively). Bounds alone are insufficient. Publish source/destination owner and interval relationships, prove disjointness or equivalence to the written forward copy (overlapping views can propagate an overwritten byte), and prove a stable fill/copy expression with no per-iteration calls, async/reactive changes or observable evaluation-order effects. Preserve zero-iteration behavior. `edge-08-views.fa` pins overlapping forward-copy and fill semantics; the ordinary indexed loops stay correct until these proofs are available.

[Benchmark protocol and baseline](../../benchmarks/README.md#native-performance-audit)

---
status: backlog
priority: Non classée
milestone: next
area: Performance
tags:
  - checks
  - performance
  - javascript
  - analyzer
ids:
- T4
---

# Reduce checker AST access costs

**Checker AST access (2–4 days; planning hypothesis 4–8% CPU).** Reduce repeated borrowed view/id/children/name decoding and child-vector materialization; shared AST/syntax helpers are 14.74% of the audit's instructions. Reuse scan-produced parents/read facts with compact per-unit storage. Preserve 512 MiB and deterministic diagnostics; analysis-pass changes belong to O35 after semantics.

When a caller only needs a node's kind, read it without decoding the node. See [analyzer audit T4](../reviews/analyzer-size-2026-11-25.md).

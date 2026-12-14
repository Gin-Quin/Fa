---
status: backlog
priority: Non classée
milestone: next
area: Benchmarks
tags:
  - performance
  - benchmarks
---

# Decide retention of raw benchmark series

**Raw benchmark series in the repository.** `benchmarks/results/` holds raw JSON benchmark series (about 178 MB across 63 top-level JSON files, checked 2026-12-11). Decide the retention (the generated Markdown tables and the current baseline stay; older raw series leave the tree), check what the audit driver's tests read, and stop committing a raw series per run.

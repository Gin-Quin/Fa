---
status: backlog
priority: Non classée
area: Benchmarks
tags:
  - performance
  - benchmarks
---

# Decide retention of raw benchmark series

**Raw benchmark series in the repository.** `benchmarks/results/` holds raw JSON benchmark series (about 178 MB across 63 top-level JSON files, checked 2026-12-11). Decide the retention (the generated Markdown tables and the current baseline stay; older raw series leave the tree), check what the audit driver's tests read, and stop committing a raw series per run.

[5. fa check and the three project shapes](../todo.md#5.%20fa%20check%20and%20the%20three%20project%20shapes)

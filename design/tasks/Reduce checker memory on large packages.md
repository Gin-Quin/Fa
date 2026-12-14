---
status: backlog
priority: Non classée
area: Performance
tags:
  - checks
  - tooling
  - concurrency
  - performance
ids:
- '42'
---

# Reduce checker memory on large packages

**Memory of `fa check` on a large package (measured 2026-11-25, `analyzer-data-model.md`).** At 2,000 files with five workers the peak resident memory is 458 to 507 MB, above the note's 448 MiB ceiling and at the edge of the 512 MB rule for every tool. Attribute it first (the accounting the note calls A3: lists, live capacities, per worker), then cut.

[Compiler costs and remaining ownership cases](../todo.md#Compiler%20costs%20and%20remaining%20ownership%20cases)

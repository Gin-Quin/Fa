---
status: backlog
priority: Non classée
area: Performance
tags:
  - strings
  - performance
---

# Recheck string CPU performance after merge

**Post-merge string CPU recheck (2026-11-16).**
The [faithful-port string audit](../../benchmarks/results/2026-11-16-strings-trunk.md) passes all36 instruction gates versus clean main cbe3c5a6 (largest increase +0.644%). Preserve its first21-round CPU series. Respond/words/records/calc/sexp/word-count fail the identical-binary control; strlist straddles1.10 despite a passing control. Append a separately labeled quiet supplemental recheck before drawing CPU conclusions for those rows. String-building has a passing control and remains behind Goose (1.546/1.563); see [construction and destination profiling](Profile%20string%20construction%20and%20returns.md).

[4. Performance](../todo.md#4.%20Performance)

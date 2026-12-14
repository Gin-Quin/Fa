---
status: backlog
priority: Non classée
milestone: next
area: Benchmarks
tags:
  - collections
  - performance
  - benchmarks
---

# Profile map initialization and short keys

**Maps.** Separate the 64-bit borrow-initializer proof from short string keys in `word-count`. Preserve key widths and stable GrowingMap slots. Compare `lru` and `words` independently.

[Benchmark protocol and baseline](../../benchmarks/README.md#native-performance-audit)

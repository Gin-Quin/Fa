---
status: backlog
priority: Non classée
area: Benchmarks
tags:
  - performance
  - collections
  - benchmarks
---

# Repeat map probe and scalar CPU controls

**Collection CPU controls.**
Obtain separately labelled quiet lru/word-count comparisons for the successors: positive-probe controls fail on all three map rows; scalar64 lru/word-count controls fail. Preserve every first series in `benchmarks/results/2026-11-16-collections-{probes,headers,positive,scalar64}.json` and the accepted header lru win. Scalar64 words has a passing control but remains 1.171 / 1.137× Goose (ratio of medians / paired median), ahead of Rust; String work remains separate. Further private-header register/alignment tuning requires a new passing CPU comparison.

[Test harness and performance](../todo.md#Test%20harness%20and%20performance)

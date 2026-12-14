---
status: backlog
priority: Non classée
milestone: next
area: Performance
tags:
  - strings
  - performance
depends-on:
  - "[[Verify benchmark tool availability]]"
---

# Validate string runtime optimizations

**String micro-optimizations measured on `perf/strings` (2026-11-17, branch deleted 2026-12-06).**
Three small C runtime idioms gave every instruction win of that branch (−1.85% string-building, −4.21% strlist, −1.64% words, no row worse), CPU unproven (3/3 controls failed): an SSE2 byte mask in `next_byte`'s separator search on x86-64, `always_inline` on `each_ascii_match` (keeps its fixed callback visible), and direct filling of pre-counted one-byte ASCII view arrays in `split_text`. The backend split-stream mechanism (`split_streams.rs`) and the inline one-byte place append were rejected (a regression on `words` without the SSE2 mask; backend-side proofs contrary to `resolved-forms.md`). Retry only when string performance reopens, with Goose, Valgrind and clang installed (item 8 of the older queue). Evidence: `/home/castor/fa-lead/reports/perf-strings.md`, `triage-perf-strings.md`; commits `9928d5ff`, `025578ae` under `refs/archive/perf/strings`.

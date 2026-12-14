---
status: backlog
priority: Non classée
area: Performance
tags:
  - ownership
  - performance
---

# Store borrowed slice keys for explicit words

**Stored borrowed slice keys for explicit words.** Standard Map remains the
main comparator with a 1.10-times-Goose goal (Int32 counters are delivered).
`benchmarks/audit/ports/words-slice-key/main.fa` gets REL001/REL002 for a
`key: String in text` slot field. Define owner-scoped stored slice lifetimes
and representation before an explicit table can match Goose; do not substitute
owning keys or hand-encoded ranges. Its intended Rust row is words_open.rs.

[4. Performance](../todo.md#4.%20Performance)

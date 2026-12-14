---
status: backlog
priority: Non classée
area: Benchmarks
tags:
  - collections
  - performance
  - benchmarks
---

# Port sexp to growing pool links

Port `sexp` following the [port audit](../../benchmarks/audit/ports/README.md) and [implementation plan](../pool-links.md#implementation-and-evidence), slice 8. Update the Rust pairing and keep the recursive variant. Preserve reverse sibling order and the parser error path.

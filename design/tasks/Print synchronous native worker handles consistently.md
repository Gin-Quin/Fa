---
status: backlog
priority: Non classée
area: Runtime
tags:
  - native
  - concurrency
  - runtime
---

# Print synchronous native worker handles consistently

**Natively, a worker handle of a synchronous program prints its state inside a printed value.**
`repr_of` gives `SyncKind::Worker` the representation of its state when the program has no asynchronous code (`lower/values.rs`), so `append_value` prints its fields: `describe(counter)` prints `value { count = 5 }`, `(1, counter)` `(1, { count = 5 })`, where the decision wants `value <Worker>`, `(1, <Worker>)` (base too; `design/reviews/repros/print-not-data-engines/worker-sync-native/main.fa`, refused by `fa check` for Bun and web, `CONC010`). The marker would come from the type, not the representation.

[Runtime type tests and printing](../todo.md#Runtime%20type%20tests%20and%20printing)

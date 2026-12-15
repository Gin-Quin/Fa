---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, javascript, assignments]
---

# Destroy replaced JavaScript values after evaluating branches

[Replace a ticket with the result of a branch](../reviews/repros/alpha-replacement/statement.foreign.fa). On `0d4542476`, native O0 and O3 print `make 1`, `then`, `make 2`, `drop 1`, `now 2`, `drop 2`. Bun and Node omit `drop 1`. Replacing a record field or an array item has the same result. Removing the log inside the branch restores the destruction.

Evaluate the target once, obtain the incoming value and [destroy the old value](../../documentation/advanced/memory-management.md#lifetimes-and-destruction) exactly once when the write succeeds. Keep the old value owned if control leaves before the assignment. Check direct writes, multi-field updates, conditional results and explicit exits. Include an uninitialized or moved destination, an effectful key and a new map entry. This case needs no function environment or [other task ownership changes](Implement%20unique%20JavaScript%20resource%20and%20task%20ownership.md).

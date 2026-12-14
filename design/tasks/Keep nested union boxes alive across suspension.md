---
status: backlog
priority: Non classée
area: References
tags:
  - concurrency
  - unions
  - native
  - references
---

# Keep nested union boxes alive across suspension

**Keep nested union boxes alive across suspension.** A native call can borrow a projected union field inside a record synchronously. A started or suspending call, or a call returning a possible task borrower, can outlive that temporary. Native lowering refuses this case until task records can hold nested boxes. Store the converted record in a binding first and give that binding to the call. See `design/reviews/repros/beta-unions/async-awaited.fa`, `design/reviews/repros/beta-unions/async-nested.fa`, `design/reviews/repros/beta-unions/async-nested-read.fa` and `design/reviews/repros/beta-unions/returned-function.fa`.

[Writable views and variadics](../todo.md#Writable%20views%20and%20variadics)

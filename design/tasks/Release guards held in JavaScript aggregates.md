---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, javascript, concurrency, tasks, tests]
---

# Release guards held in JavaScript aggregates

[Leave the scope of a record holding a guard](../reviews/repros/alpha-guards/direct-object-local.fa). The mutex is no longer locked when the second acquisition runs. On `0d4542476`, Bun and Node print 42 and stop with code 101 at the second lock. Native O0 and O3 print 42 twice. An [unread array of guards](../reviews/repros/alpha-guards/direct-array-unread.fa) also blocks the second lock on both JavaScript engines. Expect 42 once. Neither example starts a child.

The same happens for either tuple position and a tuple inside a record alongside a shared handle. A local holding the guard directly works. When a caller [takes a completed task's pair](../reviews/repros/alpha-guards/held-second-take.fa), the caller must read the guard and then release it on scope exit. Expect 42 twice here too.

Use the [actual owner](../../documentation/advanced/memory-management.md#unique-values) to release each guard once. Check moved fields, a changed owner, an alias of the shared mutex, cancellation and a queued successor. Preserve direct locking and leave [untaken results](Release%20unclaimed%20mutex%20guards%20returned%20by%20JavaScript%20tasks.md) to their task.

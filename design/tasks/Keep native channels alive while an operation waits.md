---
status: todo
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, native, concurrency, ownership, channels]
---

# Keep native channels alive while an operation waits

A [reader waiting on an empty channel](../reviews/repros/alpha-workers/channel-replacement/receive.fa) or a [writer waiting on a full channel](../reviews/repros/alpha-workers/channel-replacement/send.fa) must finish using the channel it started with. Replacing the module binding can remove the last other handle while the task is suspended. The replacement is independent of the pending operation.

On `1a904fba1` the output agrees with Bun, but the native memory checks fail during cancellation at both optimization levels. Keeping another handle or leaving the binding alone passes. This case needs neither a worker nor a queued notification. The reader also fails at `800260f04`.

Retain the selected channel through the entire pending operation. Release it once after completion or withdrawal. Exercise immediate and delayed operations, closure, reassignment, cancellation before and after delivery, and the lifetime of an owned item. Require clean native leak and Valgrind checks at both optimization levels and unchanged behavior of the replacement.

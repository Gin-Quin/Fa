---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, concurrency, tasks, native, javascript, checks]
---

# Transfer a mutex guard to its next owner before leaving a block

[Move a local guard out of a block](../reviews/repros/alpha-guards/move-out-of-block.fa). At `8cf0cddbc` both checks accept the code. A second handle to the mutex reports `free true` while the new owner still holds the guard. Bun, Node and both web builds then fail to read the value. Native O0 and O3 read 42 despite the early release. Require `free false`, 42 and `after true` as when returning the acquisition directly.

[Move the guard into a record](../reviews/repros/alpha-guards/move-into-record.fa) or a tuple. The same premature release occurs. [Move a field out of a record](../reviews/repros/alpha-guards/move-out-of-record.fa) and both native levels still release early. The six JavaScript runs give the right answers in this direction. Retain them when [record cleanup](Release%20guards%20held%20in%20JavaScript%20aggregates.md) is enabled.

Follow the [ownership of a guard](../../documentation/advanced/concurrency.md) across the actual move. The source must stop owning exactly the transferred value. Keep a second guard on a different mutex in the source, then check that only its mutex becomes free. Test both outcomes of a conditional move, parenthesized results, replacement, discarded results, implicit and explicit returns. Ordinary reads and borrowed arguments preserve ownership.

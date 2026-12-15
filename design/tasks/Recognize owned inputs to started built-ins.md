---
status: todo
priority: P2
milestone: alpha
area: Ownership
tags: [ownership, checks, tasks, concurrency, channels]
---

# Recognize owned inputs to started built-ins

[Start a send of a fresh array](../reviews/repros/alpha-workers/started/payload.fa). The standalone checker on `5fff5e1ba` rejects it with `CONC018`. Naming the array first passes the check. A send takes ownership of its payload and returns no task borrowing the array.

Apply [the input ownership rule](../../documentation/advanced/concurrency.md#tasks-and-references) at the resolved operation. Keep escaping borrows of computed inputs invalid. Remove the refusal marker when this passes. Check the named and inline forms, including pre-turn cancellation, failure during binding and delivery exactly once. Verify the result `[42]` with [the scheduled operation](Schedule%20suspending%20primitives%20invoked%20with%20start.md).

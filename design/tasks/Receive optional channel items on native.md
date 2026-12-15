---
status: todo
priority: P2
milestone: alpha
area: Tasks
tags: [tasks, native, channels, types, tests]
---

# Receive optional channel items on native

With capacity one, receive [an optional integer](../reviews/repros/alpha-channels/rendezvous/optional.fa) or [a value of type None](../reviews/repros/alpha-channels/rendezvous/none.fa). At `e01187949` the standalone checker accepts both programs. Both package analysis paths also accept equivalent entries. Native O0 and O3 fail to convert the optional item to a scalar or reject the operation on `None`. This occurs with `tryReceive` and with `await receive` even in isolation. Bun and Node print `true none true 42 none true 7 none` on separate lines in the first case, and the same sequence with `none` in place of both numbers in the second.

The [channel](../../documentation/advanced/concurrency.md#the-channel-type) must consume exactly one item on success, even when the value is `none`. The next send must have room. Keep the flattened result, drain the buffered value after closing and leave a failed receive empty. Check ordinary and suspending paths. Here the payload is optional. [An optional receiver](Lower%20awaited%20operations%20on%20optional%20native%20handles.md) has a different failure.

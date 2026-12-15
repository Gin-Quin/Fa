---
status: blocked
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, workers, channels, concurrency, cancellation]
depends-on: ["[[Preserve runtime kinds in shared JavaScript payloads]]", "[[Release shared guards when a JavaScript pool job expires]]"]
---

# Match unbuffered channel operations across JavaScript workers

Have two [workers](../reviews/repros/alpha-channels/rendezvous/Member.worker.fa) exchange one integer through a [channel](../../documentation/advanced/concurrency.md#the-channel-type). With capacity zero, both the [sender first](../reviews/repros/alpha-channels/rendezvous/worker-send.fa) and [receiver first](../reviews/repros/alpha-channels/rendezvous/worker-receive.fa) programs time out on Bun and Node at `e01187949`. Capacity one prints `42 true`. This also fails when the channel is shared before either operation. The [local receiver](Receive%20pending%20sends%20on%20unbuffered%20JavaScript%20channels.md) has a separate order dependency.

Represent unmatched operations in the shared channel. At zero capacity, commit each value to exactly one live receiver and acknowledge its sender once. Preserve order and consecutive matches while earlier owners are still asleep. A nonblocking probe may pair with a queued peer but never queues itself. Close or cancellation must settle an unmatched operation once and preserve deliveries already committed. Check transfers in both directions with the caller and among different workers, optional values and [promotion of a handle with existing waiters](Keep%20local%20waiters%20when%20a%20JavaScript%20handle%20becomes%20shared.md).

Keep type information and ownership through transfer. Validate growth beyond the initial shared storage size. Expiry must neither strand a waiter nor interrupt a shared update before it finishes. Withdraw or dispose outstanding operations once before worker retirement. Keep timeout delivery independent.

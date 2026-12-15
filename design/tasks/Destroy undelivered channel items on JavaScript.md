---
status: blocked
priority: P1
milestone: alpha
area: Ownership
depends-on:
  - "[[Check cancellation before registering JavaScript waits]]"
  - "[[Drop JavaScript record tasks in the required order]]"
tags: [ownership, javascript, channels, concurrency]
---

# Destroy undelivered channel items on JavaScript

On `5f094ab1e`, Bun prints only `closed` for a [send to a closed channel](../reviews/repros/alpha-channels/closed.foreign.fa). Native prints `drop refused`, `closed`, then `drop buffered`. This requires neither a suspended task nor reassignment. Bun also omits both destructors in the [pending send](../reviews/repros/alpha-channels/closed-pending.foreign.fa).

Destroy a rejected or withdrawn item once. Keep the [remaining buffer](Release%20buffered%20items%20with%20the%20last%20JavaScript%20channel%20handle.md) available after closure. Check that a successful handoff transfers ownership to the reader and that a second handle keeps the buffer alive. See [shared handles](../../documentation/advanced/memory-management.md#shared-handles) and [channels](../../documentation/advanced/concurrency.md#channels).

[Send an owned task to a closed channel](../reviews/repros/alpha-channels/closed-task.fa). Rejection must destroy the task and withdraw its pending receive. On `5fff5e1ba`, Bun and Node print `closed` and `none`. The rejected task still takes 42. Native at both optimization levels prints `closed` and 42. Both JavaScript engines also omit the destructors in the two item examples above. The [native lifetime issue](Keep%20native%20channels%20alive%20while%20an%20operation%20waits.md) affects the order of the pending example.

[Try sending into a full buffer](../reviews/repros/alpha-channels/try-full.foreign.fa) or a closed channel. Native drops the second item before reporting `false` and the buffered item at exit. Bun and Node do neither.

[Cancel a blocked sender and drain the buffer](../reviews/repros/alpha-channels/cancel-drain.foreign.fa). On `5fff5e1ba`, only native drops the pending item before `cancel`. The reader destroys the buffered item on all four runs. [Let both sends complete](../reviews/repros/alpha-channels/refill.foreign.fa) and both readers already destroy their items once in order. Preserve this distinction between delivery, cancellation and ownership of the remaining buffer.

A [running sender that cancels itself](../reviews/repros/alpha-channels/rendezvous/cancel-before-send.fa) cannot begin a blocking send. Its live successor must supply 2, complete with `true` and leave the first task cancelled. Without a successor expect `none`. Test with a full capacity-one buffer too, draining the existing item first. On `632e147bf` both JS engines admit the cancelled sender into the full queue. Preserve an immediate handoff to a waiting receiver and an immediate write to free space.

[Cancel a sender that has offered a child task](../reviews/repros/alpha-channels/rendezvous/cancel-offer.fa). That child is waiting to send 1 on a different full channel. At `e01187949`, both JS engines print 0 and 1. Native O0 and O3 print 0 and `none`. Closing the outer channel and awaiting the sender gives the same difference. [Take the offered task before cancellation](../reviews/repros/alpha-channels/rendezvous/keep-offer.fa). All four builds print `true`, 0 and 1. Withdrawal must destroy only the input the sender still owns.

In the [capacity-one example](../reviews/repros/alpha-collection/cancel-buffered.fa) at `699e69655`, Bun and Node give `0`, `1`, `true`, `cancelled`. Expect the live sender's 2 in place of 1, as on native. Allow an immediate send when a reader is waiting or there is room in the buffer.

Offer a live child task to a full channel from a pool job. Cancel the sender while it waits. On `8cf0cddbc` the child can finish after the sender has gone. Require the withdrawn offer to dispose of the task exactly once and keep the original buffered item available. A successful offer transfers that responsibility to the channel.

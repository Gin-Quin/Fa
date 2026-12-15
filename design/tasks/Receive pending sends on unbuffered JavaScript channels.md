---
status: blocked
priority: P1
milestone: alpha
area: Tasks
depends-on:
  - "[[Cancel tasks held in local collections on JavaScript]]"
  - "[[Destroy undelivered channel items on JavaScript]]"
  - "[[Keep a delivered channel item until the JavaScript receiver resumes]]"
tags: [tasks, javascript, channels, concurrency, tests]
---

# Receive pending sends on unbuffered JavaScript channels

With a [local sender started first](../reviews/repros/alpha-channels/rendezvous/local-send.fa) and capacity zero, Bun and Node stop with code 101 on `e01187949`. Starting the [receiver first](../reviews/repros/alpha-channels/rendezvous/local-receive.fa) prints `42 true`. Native at both optimization levels prints that in either order. Changing just the capacity to one works on every target.

A [channel](../../documentation/advanced/concurrency.md#the-channel-type) with zero capacity holds no buffered items. A receiver must take the oldest live sender's value directly and finish that send once. Include `tryReceive`, the ready path, a yield before resumption, a cancelled first sender, a closed channel, an optional item and backpressure at capacity one. Preserve [undelivered items](Destroy%20undelivered%20channel%20items%20on%20JavaScript.md) and [ownership through resumption](Stop%20cancelled%20JavaScript%20tasks%20at%20the%20wait%20boundary.md). No worker is involved.

A queued send need not be live. With direct transfer enabled in a trial on `632e147bf`, Bun and Node deliver 1 from a [cancelled task](../reviews/repros/alpha-channels/rendezvous/cancel-before-send.fa) or a [cancelled parent’s child](../reviews/repros/alpha-channels/rendezvous/received-nested.fa). With no live successor, the immediate probe must return `none`. For a suspended receive, arrange a live successor or have another task close the channel. Expect the successor's item or `none` on closure. A receive cannot tell that the parent should already have withdrawn its child's send.

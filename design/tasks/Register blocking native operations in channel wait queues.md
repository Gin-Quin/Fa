---
status: blocked
priority: P1
milestone: alpha
area: Tasks
tags: [tasks, native, channels, workers, concurrency]
depends-on: ["[[Keep native channel storage alive through wait withdrawal]]"]
---

# Register blocking native operations in channel wait queues

In [two separate workers](../reviews/repros/alpha-channels/rendezvous/Member.worker.fa) at `e01187949`, the [sender first](../reviews/repros/alpha-channels/rendezvous/worker-send.fa) and [receiver first](../reviews/repros/alpha-channels/rendezvous/worker-receive.fa) forms both time out at native O0 and O3. Changing only the capacity to one prints `42 true`. The two [local asynchronous tasks](../reviews/repros/alpha-channels/rendezvous/local-send.fa) work even at zero. The [shared JavaScript failure](Match%20unbuffered%20channel%20operations%20across%20JavaScript%20workers.md) has the same inputs.

At zero capacity, a blocked thread and the opposite operation must meet directly. A count of waiting threads leaves the peer unable to find the value or its destination. Register sends and receives in order with the asynchronous waiters. Complete the selected waiter once. Preserve the lifetime of the channel until operations have left their queues and finished using it. Exercise probes after registration, both orders of blocking and asynchronous peers, multiple matches before resumption, closed and buffered channels, cancellation and genuine deadlock reporting.

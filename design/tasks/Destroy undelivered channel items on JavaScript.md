---
status: todo
priority: P1
milestone: alpha
area: Ownership
tags: [ownership, javascript, channels, concurrency]
---

# Destroy undelivered channel items on JavaScript

On `5f094ab1e`, Bun prints only `closed` for a [send to a closed channel](../reviews/repros/alpha-channels/closed.foreign.fa). Native prints `drop refused`, `closed`, then `drop buffered`. This requires neither a suspended task nor reassignment. Bun also omits both destructors in the [pending send](../reviews/repros/alpha-channels/closed-pending.foreign.fa).

Destroy a rejected or withdrawn item once. Keep buffered items available to readers after closure and destroy any remaining items when the last handle goes away. Check that a successful handoff transfers ownership to the reader and that a second handle keeps the buffer alive. See [shared handles](../../documentation/advanced/memory-management.md#shared-handles) and [channels](../../documentation/advanced/concurrency.md#channels).

[Send an owned task to a closed channel](../reviews/repros/alpha-channels/closed-task.fa). Rejection must destroy the task and withdraw its pending receive. On `5fff5e1ba`, Bun and Node print `closed` and `none`. The rejected task still takes 42. Native at both optimization levels prints `closed` and 42. Both JavaScript engines also omit the destructors in the two item examples above. The [native lifetime issue](Keep%20native%20channels%20alive%20while%20an%20operation%20waits.md) affects the order of the pending example.

[Try sending into a full buffer](../reviews/repros/alpha-channels/try-full.foreign.fa) or a closed channel. Native drops the second item before reporting `false` and the buffered item at exit. Bun and Node do neither. [Replace a channel](../reviews/repros/alpha-channels/replace.foreign.fa). The last owner must drop its undelivered item before printing `replace`. A surviving alias can still read it.

[Cancel a blocked sender and drain the buffer](../reviews/repros/alpha-channels/cancel-drain.foreign.fa). On `5fff5e1ba`, only native drops the pending item before `cancel`. The reader destroys the buffered item on all four runs. [Let both sends complete](../reviews/repros/alpha-channels/refill.foreign.fa) and both readers already destroy their items once in order. Preserve this distinction between delivery, cancellation and ownership of the remaining buffer.
